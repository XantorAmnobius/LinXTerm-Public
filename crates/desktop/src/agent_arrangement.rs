//! What agents read of the window as it is arranged, folder comparisons on its file panels, and
//! the changes the common event feed reports beside connections: VPN phases and
//! browser downloads. Changing the arrangement goes through agent_workspace, where a person agrees.
use super::*;
use linxterm_core::agent_events::{self, Now};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// A comparison waiting for its two listings.
pub(super) struct PendingCompare {
    left: String,
    right: String,
    left_job: u64,
    right_job: u64,
    fold_case: bool,
    started: Instant,
}

/// The most comparisons kept at once, and how long one waits to be read.
const MOST_COMPARES: usize = 8;
const COMPARE_KEPT: Duration = Duration::from_secs(600);
/// The most differences in one answer; offset reads further.
const MOST_DIFFERENCES: usize = 500;

impl qobject::SessionManager {
    /// The window tells this whenever its windows, panes, tab groups or MultiExec change.
    pub(super) fn note_arrangement(mut self: Pin<&mut Self>, arrangement: Value) {
        if arrangement == self.rust().agent_state.arrangement {
            return;
        }
        let summary = agent_events::arrangement_summary(&arrangement);
        let before = agent_events::arrangement_summary(&self.rust().agent_state.arrangement);
        self.as_mut().rust_mut().agent_state.arrangement = arrangement;
        if let Some(summary) = summary.filter(|_| before.is_some()) {
            self.as_mut().rust_mut().live.note_workspace_event(summary);
        }
    }

    pub(super) fn workspace_read(&self) -> Result<Value, String> {
        if self.rust().live.desktop_permission().is_none() {
            return Err("Enable global agent access in the window.".into());
        }
        let mut value = match &self.rust().agent_state.arrangement {
            Value::Object(_) => self.rust().agent_state.arrangement.clone(),
            _ => json!({"windows":[],"multi_exec":{"on":false,"tab_ids":[]}}),
        };
        value["next"] = json!("Change it with control_gui_workspace (arrange_panes, select_tab, move_tab, group_tabs, ungroup_tabs) once a person agrees. Type into several terminal tabs at once with send_gui_text_to_tabs.");
        // Whether a trace records, and the saved ones by name; never what they hold.
        if let Ok(data) = self.data_folder() {
            let status = linxterm_core::trace::status(&data);
            value["trace"] = json!({"recording":status["recording"],
                "saved":status["saved"].as_array().map(|s| s.iter().map(|t| t["name"].clone()).collect::<Vec<_>>())});
        }
        value["untrusted"] = json!(true);
        Ok(value)
    }

    /// VPN phases and browser downloads, for the feed, looked at twice a second.
    pub(super) fn watch_for_agents(mut self: Pin<&mut Self>) {
        let now = Instant::now();
        if self
            .rust()
            .agent_state
            .next_watch
            .is_some_and(|next| now < next)
        {
            return;
        }
        self.as_mut().rust_mut().agent_state.next_watch = Some(now + Duration::from_millis(500));
        if self.rust().live.desktop_permission().is_none() {
            self.as_mut().rust_mut().agent_state.watched.clear();
            return;
        }
        let mut items = Vec::new();
        for (id, connection) in &self.rust().vpns {
            let status = connection.status();
            let phase = serde_json::to_value(status.phase)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            items.push(Now {
                kind: "vpn",
                id: id.clone(),
                state: phase.clone(),
                event: json!({"event":"vpn","id":id,"phase":phase,"message":status.message}),
            });
        }
        for download in self.rust().browser.downloads.view() {
            let stage = serde_json::to_value(download.stage)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            items.push(Now {
                kind: "download",
                id: download.id.to_string(),
                state: stage.clone(),
                event: json!({"event":"download","id":download.id,"name":download.name,
                    "stage":stage,"message":download.message}),
            });
        }
        let events = self
            .as_mut()
            .rust_mut()
            .agent_state
            .watched
            .changes(&["vpn", "download"], items);
        for event in events {
            self.as_mut().rust_mut().live.note_workspace_event(event);
        }
    }

    /// Compares a folder on one connected file panel with a folder on another, as the two-pane
    /// file manager does: start lists both, result reads the differences once both are listed.
    pub(super) fn files_compare(mut self: Pin<&mut Self>, a: &Value) -> Result<Value, String> {
        let state = &mut self.as_mut().rust_mut().agent_state;
        state
            .compares
            .retain(|_, c| c.started.elapsed() < COMPARE_KEPT);
        if a["action"] == "result" {
            let id = a["compare_id"]
                .as_u64()
                .ok_or("Choose the compare_id that start returned.")?;
            return self.compare_result(id, a);
        }
        if a["action"] != "start" {
            return Err("Choose start or result.".into());
        }
        let text = |key: &str| -> Result<String, String> {
            a[key]
                .as_str()
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("Choose {key}."))
        };
        let (left, right) = (text("tab_id")?, text("right_tab_id")?);
        let (left_path, right_path) = (text("path")?, text("right_path")?);
        if left == right {
            return Err("Choose two different file panels: a File tab's second pane counts as one, and two tabs on the same server do too.".into());
        }
        if self.rust().agent_state.compares.len() >= MOST_COMPARES {
            return Err("Read the comparisons already started first.".into());
        }
        let submit = |id: &str, path: String| -> Result<u64, String> {
            let connection = self.rust().files.get(id).ok_or(
                "That tab's file panel is not connected. A person connects it in the LinXTerm window.",
            )?;
            connection.submit(linxterm_core::sftp::Operation::Tree { path })
        };
        let left_job = submit(&left, left_path)?;
        let right_job = match submit(&right, right_path) {
            Ok(job) => job,
            Err(error) => {
                if let Some(c) = self.rust().files.get(&left) {
                    c.release_tree(left_job);
                }
                return Err(error);
            }
        };
        let state = &mut self.as_mut().rust_mut().agent_state;
        state.next_compare += 1;
        let id = state.next_compare;
        state.compares.insert(
            id,
            PendingCompare {
                left: left.clone(),
                right: right.clone(),
                left_job,
                right_job,
                fold_case: a["fold_case"].as_bool().unwrap_or(false),
                started: Instant::now(),
            },
        );
        self.as_mut().rust_mut().live.last_agent_action =
            format!("Agent compared folders · {left}");
        Ok(json!({"compare_id":id,"state":"running","tab_id":left,"right_tab_id":right}))
    }

    fn compare_result(mut self: Pin<&mut Self>, id: u64, a: &Value) -> Result<Value, String> {
        let pending = self
            .rust()
            .agent_state
            .compares
            .get(&id)
            .ok_or("No comparison has that compare_id: start it again.")?;
        let (left_id, right_id) = (pending.left.clone(), pending.right.clone());
        let (left_job, right_job, fold) = (pending.left_job, pending.right_job, pending.fold_case);
        let tree_of = |tab: &str, job: u64| -> Result<Option<_>, String> {
            let connection = self
                .rust()
                .files
                .get(tab)
                .ok_or("A file panel of this comparison has closed.")?;
            if let Some(tree) = connection.remote_tree(job) {
                return Ok(Some(tree));
            }
            let snapshot = connection.snapshot();
            if snapshot.job.id == job && snapshot.job.state == "running" {
                return Ok(None);
            }
            if snapshot.job.id == job && !snapshot.job.message.is_empty() {
                return Err(snapshot.job.message);
            }
            Err("The listing ended before it could be compared. Start again.".into())
        };
        let outcome =
            tree_of(&left_id, left_job).and_then(|l| Ok((l, tree_of(&right_id, right_job)?)));
        let (left, right) = match outcome {
            Ok((Some(left), Some(right))) => (left, right),
            Ok(_) => return Ok(json!({"compare_id":id,"state":"running"})),
            Err(error) => {
                self.as_mut().forget_compare(id);
                return Err(error);
            }
        };
        let differences =
            linxterm_core::sftp::compare::compare(&left.entries, &right.entries, fold);
        let offset = a["offset"].as_u64().unwrap_or(0) as usize;
        let limit = a["limit"]
            .as_u64()
            .unwrap_or(MOST_DIFFERENCES as u64)
            .clamp(1, MOST_DIFFERENCES as u64) as usize;
        let page: Vec<_> = differences.iter().skip(offset).take(limit).collect();
        let next = (offset + page.len() < differences.len()).then_some(offset + page.len());
        let value = json!({"compare_id":id,"state":"done","tab_id":left_id,"right_tab_id":right_id,
            "left_root":left.root,"right_root":right.root,"left_items":left.entries.len(),
            "right_items":right.entries.len(),"total":differences.len(),"differences":page,
            "next_offset":next,"untrusted":true,
            "next":"Copy with gui_file_operation (download from one panel, upload to the other, inside a --transfer-root), and remove with remove_preview then remove_tree; changes need input permission."});
        // Kept for paging while it lasts; the listings themselves are let go once all is read.
        if next.is_none() {
            self.as_mut().forget_compare(id);
        }
        Ok(value)
    }

    fn forget_compare(mut self: Pin<&mut Self>, id: u64) {
        if let Some(gone) = self.as_mut().rust_mut().agent_state.compares.remove(&id) {
            for (tab, job) in [(&gone.left, gone.left_job), (&gone.right, gone.right_job)] {
                if let Some(connection) = self.rust().files.get(tab) {
                    connection.release_tree(job);
                }
            }
        }
    }
}
