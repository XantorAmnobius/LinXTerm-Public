//! The trained part of the risk detector: a small set of boosted decision trees over what
//! [`classify`](super::classify) noticed, small enough to run on any processor in microseconds.
//!
//! The model is trained by `cargo run -p linxterm-core --example risk_train --release`, from the
//! labelled commands in `crates/core/risk-data`, and embedded in the program. It gives a second
//! opinion beside the fixed rules: the line's score is the higher of the two.
use super::classify::{Area, Signal, Traits, AREAS};
use super::inspect::Inspected;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const FEATURE_VERSION: u32 = 1;

/// The facts a line is judged on, in the model's order.
pub fn feature_names() -> Vec<String> {
    let mut names: Vec<String> = AREAS
        .iter()
        .map(|a| format!("area_{a:?}").to_lowercase())
        .collect();
    names.extend(
        [
            "areas",
            "highest_tier",
            "commands",
            "unclear",
            "decoded",
            "hidden_run",
            "disguises",
            "random_text",
            "recursive",
            "force",
            "system_path",
            "root_path",
            "device",
            "wildcard",
            "url",
            "ip_address",
            "temp_path",
            "secret_path",
            "privileged",
            "pipes_to_shell",
            "script_run",
            "unknown_program",
            "listener",
            "system_redirect",
            "production",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    names
}

pub fn features(
    inspected: &Inspected,
    signals: &[Signal],
    traits: &Traits,
    production: bool,
) -> Vec<f32> {
    let mut by_area = [0f32; AREAS.len()];
    for signal in signals {
        let slot = &mut by_area[signal.area.index()];
        *slot = slot.max(signal.strength);
    }
    let areas = signals
        .iter()
        .filter(|s| s.area != Area::Inspect)
        .map(|s| s.area)
        .collect::<std::collections::BTreeSet<_>>();
    let tier = areas.iter().map(|a| a.tier()).max().unwrap_or(0);
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    let mut out: Vec<f32> = by_area.to_vec();
    out.extend([
        areas.len() as f32,
        tier as f32,
        inspected.commands.len().min(16) as f32,
        inspected.unclear.len().min(8) as f32,
        inspected.decoded.min(4) as f32,
        b(inspected.hidden_run),
        inspected.disguises.len().min(4) as f32,
        b(inspected.random_text),
        b(traits.recursive),
        b(traits.force),
        b(traits.system_path),
        b(traits.root_path),
        b(traits.device),
        b(traits.wildcard),
        b(traits.url),
        b(traits.ip_address),
        b(traits.temp_path),
        b(traits.secret_path),
        b(traits.privileged),
        b(traits.pipes_to_shell),
        b(traits.script_run),
        b(traits.unknown_program),
        b(traits.listener),
        b(traits.system_redirect),
        b(production),
    ]);
    out
}

/// One tree, as flat arrays: a node with `feature < 0` is a leaf holding `value`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tree {
    pub feature: Vec<i32>,
    pub threshold: Vec<f32>,
    pub left: Vec<u32>,
    pub right: Vec<u32>,
    pub value: Vec<f32>,
}

impl Tree {
    fn predict(&self, x: &[f32]) -> f32 {
        let mut node = 0usize;
        for _ in 0..64 {
            let feature = self.feature[node];
            if feature < 0 {
                return self.value[node];
            }
            node = if x.get(feature as usize).copied().unwrap_or(0.0) <= self.threshold[node] {
                self.left[node] as usize
            } else {
                self.right[node] as usize
            };
        }
        0.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub format: String,
    pub feature_version: u32,
    pub features: Vec<String>,
    pub base: f32,
    pub trees: Vec<Tree>,
    /// How it was trained and how it did on commands it never saw, for the record.
    #[serde(default)]
    pub notes: serde_json::Value,
}

impl Model {
    /// The probability that a line is risky, from 0 to 1.
    pub fn probability(&self, x: &[f32]) -> f32 {
        let margin = self.base + self.trees.iter().map(|t| t.predict(x)).sum::<f32>();
        1.0 / (1.0 + (-margin).exp())
    }
    fn check(&self) -> Result<(), String> {
        if self.format != "linxterm-risk-trees"
            || self.feature_version != FEATURE_VERSION
            || self.features != feature_names()
        {
            return Err("The risk model does not match this version of LinXTerm.".into());
        }
        for tree in &self.trees {
            let n = tree.feature.len();
            if [
                tree.threshold.len(),
                tree.left.len(),
                tree.right.len(),
                tree.value.len(),
            ]
            .iter()
            .any(|&l| l != n)
                || n == 0
            {
                return Err("The risk model is damaged.".into());
            }
            for i in 0..n {
                if tree.feature[i] >= 0
                    && (tree.left[i] as usize >= n
                        || tree.right[i] as usize >= n
                        || tree.feature[i] as usize >= self.features.len())
                {
                    return Err("The risk model is damaged.".into());
                }
            }
        }
        Ok(())
    }
}

/// The model built into this program, or why it cannot be used, in which case only the rules apply.
pub fn embedded() -> Result<&'static Model, &'static str> {
    static MODEL: OnceLock<Result<Model, String>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            let model: Model =
                serde_json::from_str(include_str!("model.json")).map_err(|e| e.to_string())?;
            model.check()?;
            Ok(model)
        })
        .as_ref()
        .map_err(|e| e.as_str())
}

/// Settings for [`train`].
#[derive(Debug, Clone)]
pub struct Training {
    pub trees: usize,
    pub depth: usize,
    pub learning_rate: f32,
    pub min_leaf: usize,
}

impl Default for Training {
    fn default() -> Self {
        Self {
            trees: 160,
            depth: 3,
            learning_rate: 0.12,
            min_leaf: 8,
        }
    }
}

/// Gradient boosting with logistic loss and exact splits. Rows can carry weights.
pub fn train(rows: &[Vec<f32>], labels: &[f32], weights: &[f32], settings: &Training) -> Model {
    let n = rows.len();
    let positive: f32 = labels.iter().zip(weights).map(|(y, w)| y * w).sum();
    let total: f32 = weights.iter().sum();
    let p = (positive / total).clamp(1e-4, 1.0 - 1e-4);
    let base = (p / (1.0 - p)).ln();
    let mut margin = vec![base; n];
    let width = rows.first().map_or(0, Vec::len);
    // Candidate thresholds per feature: midpoints between distinct values.
    let thresholds: Vec<Vec<f32>> = (0..width)
        .map(|f| {
            let mut values: Vec<f32> = rows.iter().map(|r| r[f]).collect();
            values.sort_by(|a, b| a.partial_cmp(b).unwrap());
            values.dedup();
            values.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect()
        })
        .collect();
    let mut trees = Vec::new();
    for _ in 0..settings.trees {
        let mut gradient = vec![0f32; n];
        let mut hessian = vec![0f32; n];
        for i in 0..n {
            let q = 1.0 / (1.0 + (-margin[i]).exp());
            gradient[i] = (q - labels[i]) * weights[i];
            hessian[i] = (q * (1.0 - q)).max(1e-6) * weights[i];
        }
        let mut tree = Tree {
            feature: Vec::new(),
            threshold: Vec::new(),
            left: Vec::new(),
            right: Vec::new(),
            value: Vec::new(),
        };
        let all: Vec<usize> = (0..n).collect();
        grow(
            &mut tree,
            rows,
            &gradient,
            &hessian,
            &thresholds,
            &all,
            0,
            settings,
        );
        for i in 0..n {
            margin[i] += tree.predict(&rows[i]);
        }
        trees.push(tree);
    }
    Model {
        format: "linxterm-risk-trees".into(),
        feature_version: FEATURE_VERSION,
        features: feature_names(),
        base,
        trees,
        notes: serde_json::Value::Null,
    }
}

const LAMBDA: f32 = 1.0;

#[allow(clippy::too_many_arguments)]
fn grow(
    tree: &mut Tree,
    rows: &[Vec<f32>],
    gradient: &[f32],
    hessian: &[f32],
    thresholds: &[Vec<f32>],
    members: &[usize],
    depth: usize,
    settings: &Training,
) -> u32 {
    let node = tree.feature.len() as u32;
    let g: f32 = members.iter().map(|&i| gradient[i]).sum();
    let h: f32 = members.iter().map(|&i| hessian[i]).sum();
    tree.feature.push(-1);
    tree.threshold.push(0.0);
    tree.left.push(0);
    tree.right.push(0);
    tree.value.push(-g / (h + LAMBDA) * settings.learning_rate);
    if depth >= settings.depth || members.len() < 2 * settings.min_leaf {
        return node;
    }
    let parent = g * g / (h + LAMBDA);
    let mut best: Option<(f32, usize, f32)> = None;
    for (feature, cuts) in thresholds.iter().enumerate() {
        if cuts.is_empty() {
            continue;
        }
        // Sort members by this feature once, then sweep the cuts.
        let mut order: Vec<(f32, usize)> = members.iter().map(|&i| (rows[i][feature], i)).collect();
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let (mut gl, mut hl, mut count) = (0f32, 0f32, 0usize);
        let mut at = 0;
        for &cut in cuts {
            while at < order.len() && order[at].0 <= cut {
                gl += gradient[order[at].1];
                hl += hessian[order[at].1];
                count += 1;
                at += 1;
            }
            if count < settings.min_leaf || members.len() - count < settings.min_leaf {
                continue;
            }
            let (gr, hr) = (g - gl, h - hl);
            let gain = gl * gl / (hl + LAMBDA) + gr * gr / (hr + LAMBDA) - parent;
            if gain > 1e-6 && best.is_none_or(|(b, _, _)| gain > b) {
                best = Some((gain, feature, cut));
            }
        }
    }
    let Some((_, feature, cut)) = best else {
        return node;
    };
    let (left, right): (Vec<usize>, Vec<usize>) =
        members.iter().partition(|&&i| rows[i][feature] <= cut);
    tree.feature[node as usize] = feature as i32;
    tree.threshold[node as usize] = cut;
    let l = grow(
        tree,
        rows,
        gradient,
        hessian,
        thresholds,
        &left,
        depth + 1,
        settings,
    );
    let r = grow(
        tree,
        rows,
        gradient,
        hessian,
        thresholds,
        &right,
        depth + 1,
        settings,
    );
    tree.left[node as usize] = l;
    tree.right[node as usize] = r;
    node
}
