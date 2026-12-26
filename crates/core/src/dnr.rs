//! Chrome's declarativeNetRequest rules, applied by LinXTerm itself. The browser engine runs
//! Manifest V3 extensions but never applies the rules they give it, so the rule lists an extension
//! ships with (its static rulesets switched on in its manifest) are read here and each request the
//! browser makes is decided against them: let through, blocked, or sent elsewhere. Rules an
//! extension changes while it runs are not seen. Request headers and responses are not changed.
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

/// Rules kept across every extension, as Chrome guarantees an extension at least 330,000.
pub const MOST_RULES: usize = 500_000;
const MOST_RULESET_BYTES: u64 = 64 << 20;
const MOST_RECENT: usize = 200;
const MOST_DOCUMENTS: usize = 512;
/// What `^` stands for in a compiled pattern: never in a URL.
const SEP: u8 = 0;

/// What a request is for, in Chrome's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    MainFrame,
    SubFrame,
    Stylesheet,
    Script,
    Image,
    Font,
    Object,
    Xhr,
    Ping,
    CspReport,
    Media,
    WebSocket,
    WebTransport,
    WebBundle,
    Other,
}

const KINDS: [(&str, Kind); 15] = [
    ("main_frame", Kind::MainFrame),
    ("sub_frame", Kind::SubFrame),
    ("stylesheet", Kind::Stylesheet),
    ("script", Kind::Script),
    ("image", Kind::Image),
    ("font", Kind::Font),
    ("object", Kind::Object),
    ("xmlhttprequest", Kind::Xhr),
    ("ping", Kind::Ping),
    ("csp_report", Kind::CspReport),
    ("media", Kind::Media),
    ("websocket", Kind::WebSocket),
    ("webtransport", Kind::WebTransport),
    ("webbundle", Kind::WebBundle),
    ("other", Kind::Other),
];

impl Kind {
    fn bit(self) -> u32 {
        1 << (self as u32)
    }
    pub fn name(self) -> &'static str {
        KINDS
            .iter()
            .find(|(_, k)| *k == self)
            .map(|(n, _)| *n)
            .unwrap_or("other")
    }
    fn parse(name: &str) -> Option<Kind> {
        KINDS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
    }
    /// From Qt WebEngine's `QWebEngineUrlRequestInfo::ResourceType`.
    pub fn from_qt(kind: i32) -> Kind {
        match kind {
            0 | 19 => Kind::MainFrame,
            1 | 20 => Kind::SubFrame,
            2 => Kind::Stylesheet,
            3 | 9 | 10 | 15 => Kind::Script,
            4 | 12 => Kind::Image,
            5 => Kind::Font,
            7 | 17 => Kind::Object,
            8 => Kind::Media,
            13 => Kind::Xhr,
            14 => Kind::Ping,
            16 => Kind::CspReport,
            254 => Kind::WebSocket,
            _ => Kind::Other,
        }
    }
}

/// One request, as the browser makes it.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub url: &'a str,
    /// The page's own address, at the top of the tab.
    pub top: &'a str,
    /// Where the request comes from: an origin, or empty for one a person typed.
    pub initiator: &'a str,
    pub method: &'a str,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Pass,
    Block,
    Redirect(String),
}

/// A compiled `urlFilter`.
#[derive(Debug, Clone)]
struct Pattern {
    segments: Vec<Vec<u8>>,
    domain_anchor: bool,
    start: bool,
    end: bool,
    case_sensitive: bool,
}

fn separator(b: u8) -> bool {
    !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'%'))
}

fn segment_at(url: &[u8], at: usize, segment: &[u8]) -> Option<usize> {
    let mut i = at;
    for (k, &c) in segment.iter().enumerate() {
        if c == SEP {
            if i == url.len() {
                // `^` matches the end of the address, as the last thing only.
                return (k == segment.len() - 1).then_some(i);
            }
            if !separator(url[i]) {
                return None;
            }
        } else if i >= url.len() || url[i] != c {
            return None;
        }
        i += 1;
    }
    Some(i)
}

fn find_segment(url: &[u8], from: usize, segment: &[u8]) -> Option<usize> {
    let first = segment[0];
    (from..=url.len()).find_map(|p| {
        if first != SEP && (p >= url.len() || url[p] != first) {
            return None;
        }
        segment_at(url, p, segment)
    })
}

impl Pattern {
    fn compile(filter: &str, case_sensitive: bool) -> Result<Pattern, String> {
        if !filter.is_ascii() {
            return Err("an address pattern must be ASCII".into());
        }
        let mut text = filter;
        let domain_anchor = text.starts_with("||");
        if domain_anchor {
            text = &text[2..];
        }
        let mut start = !domain_anchor && text.starts_with('|');
        if start {
            text = &text[1..];
        }
        let mut end = text.ends_with('|') && !text.is_empty();
        if end {
            text = &text[..text.len() - 1];
        }
        // Elsewhere '|' is itself, as in some ad servers' addresses.
        let raw: Vec<&str> = text.split('*').collect();
        let mut domain_anchor = domain_anchor;
        if raw.first().is_some_and(|s| s.is_empty()) {
            domain_anchor = false;
            start = false;
        }
        if raw.last().is_some_and(|s| s.is_empty()) {
            end = false;
        }
        let segments = raw
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.bytes()
                    .map(|b| {
                        if b == b'^' {
                            SEP
                        } else if case_sensitive {
                            b
                        } else {
                            b.to_ascii_lowercase()
                        }
                    })
                    .collect()
            })
            .collect();
        Ok(Pattern {
            segments,
            domain_anchor,
            start,
            end,
            case_sensitive,
        })
    }

    /// The runs of plain characters, for the index.
    fn literals(&self) -> impl Iterator<Item = Vec<u8>> + '_ {
        self.segments.iter().flat_map(|s| {
            s.split(|b| *b == SEP)
                .filter(|run| run.len() >= 3)
                .map(|run| run.to_ascii_lowercase())
        })
    }

    fn matches(&self, url: &[u8], host: (usize, usize)) -> bool {
        if self.segments.is_empty() {
            return true;
        }
        let starts: Vec<usize> = if self.domain_anchor {
            let mut at = vec![host.0];
            at.extend((host.0 + 1..host.1).filter(|&p| url[p - 1] == b'.'));
            at
        } else if self.start {
            vec![0]
        } else {
            Vec::new()
        };
        let last = self.segments.len() - 1;
        let rest = |mut position: usize, from: usize| -> bool {
            for (k, segment) in self.segments.iter().enumerate().skip(from) {
                if k == last && self.end {
                    return (position..=url.len())
                        .any(|p| segment_at(url, p, segment) == Some(url.len()));
                }
                match find_segment(url, position, segment) {
                    Some(end) => position = end,
                    None => return false,
                }
            }
            true
        };
        if starts.is_empty() {
            return rest(0, 0);
        }
        starts.into_iter().any(|p| {
            let first = &self.segments[0];
            if last == 0 && self.end {
                return segment_at(url, p, first) == Some(url.len());
            }
            match segment_at(url, p, first) {
                Some(end) => rest(end, 1),
                None => false,
            }
        })
    }
}

/// Where the host is in an address, as byte offsets.
fn host_span(url: &str) -> (usize, usize) {
    let Some(scheme_end) = url.find("://") else {
        return (0, 0);
    };
    let start = scheme_end + 3;
    let authority_end = url[start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |e| start + e);
    let authority = &url[start..authority_end];
    let host_start = authority.rfind('@').map_or(start, |a| start + a + 1);
    let host = &url[host_start..authority_end];
    let host_end = if host.starts_with('[') {
        host.find(']').map_or(authority_end, |e| host_start + e + 1)
    } else {
        host.rfind(':').map_or(authority_end, |c| host_start + c)
    };
    (host_start, host_end)
}

pub fn host_of(url: &str) -> String {
    let (a, b) = host_span(url);
    url[a..b].to_ascii_lowercase()
}

/// A list of domains, each matching itself and every name under it.
#[derive(Debug, Clone, Default)]
struct Domains(HashSet<Box<str>>);

impl Domains {
    fn read(value: &Value) -> Result<Option<Domains>, String> {
        let Some(list) = value.as_array() else {
            return if value.is_null() {
                Ok(None)
            } else {
                Err("a domain list is not a list".into())
            };
        };
        let mut set = HashSet::with_capacity(list.len());
        for d in list {
            let d = d.as_str().ok_or("a domain is not text")?;
            if d.is_empty() || !d.is_ascii() {
                return Err("a domain must be ASCII, in punycode".into());
            }
            set.insert(d.to_ascii_lowercase().into_boxed_str());
        }
        Ok(Some(Domains(set)))
    }
    fn contains(&self, host: &str) -> bool {
        let mut name = host;
        loop {
            if self.0.contains(name) {
                return true;
            }
            match name.find('.') {
                Some(dot) => name = &name[dot + 1..],
                None => return false,
            }
        }
    }
}

/// The site a name belongs to: its last two labels, or three under a country's own second level
/// (such as co.uk). An approximation of the public suffix list.
fn site(host: &str) -> &str {
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return host;
    }
    let labels: Vec<&str> = host.rsplit('.').collect();
    let keep = if labels.len() >= 3
        && labels[0].len() == 2
        && matches!(
            labels[1],
            "co" | "com"
                | "net"
                | "org"
                | "gov"
                | "edu"
                | "ac"
                | "ne"
                | "or"
                | "go"
                | "gob"
                | "nic"
        ) {
        3
    } else {
        2
    };
    if labels.len() <= keep {
        return host;
    }
    let cut: usize = labels[..keep].iter().map(|l| l.len() + 1).sum::<usize>() - 1;
    &host[host.len() - cut..]
}

const METHODS: [&str; 8] = [
    "connect", "delete", "get", "head", "options", "patch", "post", "put",
];

#[derive(Debug, Clone)]
struct Condition {
    pattern: Option<Pattern>,
    regex: Option<regex::Regex>,
    request_domains: Option<Domains>,
    excluded_request_domains: Option<Domains>,
    initiator_domains: Option<Domains>,
    excluded_initiator_domains: Option<Domains>,
    third_party: Option<bool>,
    kinds: u32,
    methods: Option<u32>,
    excluded_methods: u32,
}

#[derive(Debug, Clone)]
enum Redirect {
    Url(String),
    ExtensionPath(String),
    Substitution(String),
    Transform(Value),
}

#[derive(Debug, Clone)]
enum Action {
    Allow,
    AllowAll,
    Block,
    Upgrade,
    Redirect(Redirect),
}

impl Action {
    /// Chrome's order among rules of the same priority.
    fn rank(&self) -> u8 {
        match self {
            Action::Allow => 5,
            Action::AllowAll => 4,
            Action::Block => 3,
            Action::Upgrade => 2,
            Action::Redirect(_) => 1,
        }
    }
}

#[derive(Debug, Clone)]
struct Rule {
    id: i64,
    priority: u32,
    action: Action,
    condition: Condition,
}

fn methods(value: &Value) -> Result<Option<u32>, String> {
    let Some(list) = value.as_array() else {
        return Ok(None);
    };
    let mut bits = 0;
    for m in list {
        let m = m.as_str().ok_or("a method is not text")?;
        let i = METHODS
            .iter()
            .position(|n| *n == m)
            .ok_or_else(|| format!("an unknown method {m}"))?;
        bits |= 1 << i;
    }
    Ok(Some(bits))
}

fn kinds(value: &Value) -> Result<Option<u32>, String> {
    let Some(list) = value.as_array() else {
        return Ok(None);
    };
    let mut bits = 0;
    for k in list {
        let k = k.as_str().ok_or("a resource type is not text")?;
        bits |= Kind::parse(k)
            .ok_or_else(|| format!("an unknown resource type {k}"))?
            .bit();
    }
    Ok(Some(bits))
}

/// Why a rule is not applied: an error in it, or something LinXTerm does not do.
#[derive(Debug, PartialEq)]
enum Unused {
    Invalid(String),
    Unsupported(&'static str),
}

fn read_rule(value: &Value) -> Result<Rule, Unused> {
    let bad = |e: String| Unused::Invalid(e);
    let id = value["id"]
        .as_i64()
        .filter(|i| *i >= 1)
        .ok_or_else(|| bad("a rule needs an id of 1 or more".into()))?;
    let priority = match &value["priority"] {
        Value::Null => 1,
        p => p
            .as_u64()
            .filter(|p| *p >= 1 && *p <= u32::MAX as u64)
            .ok_or_else(|| bad("a bad priority".into()))? as u32,
    };
    let c = &value["condition"];
    if !c.is_object() {
        return Err(bad("a rule needs a condition".into()));
    }
    for unsupported in [
        "tabIds",
        "excludedTabIds",
        "responseHeaders",
        "excludedResponseHeaders",
    ] {
        if !c[unsupported].is_null() {
            return Err(Unused::Unsupported("conditions on tabs or on responses"));
        }
    }
    let case_sensitive = c["isUrlFilterCaseSensitive"].as_bool().unwrap_or(false);
    let pattern = match c["urlFilter"].as_str() {
        Some(f) => Some(Pattern::compile(f, case_sensitive).map_err(bad)?),
        None => None,
    };
    let regex = match c["regexFilter"].as_str() {
        Some(r) => {
            if pattern.is_some() {
                return Err(bad("a rule has both urlFilter and regexFilter".into()));
            }
            Some(
                regex::RegexBuilder::new(r)
                    .case_insensitive(!case_sensitive)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| bad(format!("a bad regexFilter: {e}")))?,
            )
        }
        None => None,
    };
    let include = kinds(&c["resourceTypes"]).map_err(bad)?;
    let exclude = kinds(&c["excludedResourceTypes"])
        .map_err(bad)?
        .unwrap_or(0);
    let all = (1u32 << KINDS.len()) - 1;
    let kinds = match include {
        Some(k) => k & !exclude,
        None if exclude != 0 => all & !exclude,
        None => all & !Kind::MainFrame.bit(),
    };
    let condition = Condition {
        pattern,
        regex,
        request_domains: Domains::read(&c["requestDomains"]).map_err(bad)?,
        excluded_request_domains: Domains::read(&c["excludedRequestDomains"]).map_err(bad)?,
        initiator_domains: Domains::read(&c["initiatorDomains"]).map_err(bad)?,
        excluded_initiator_domains: Domains::read(&c["excludedInitiatorDomains"]).map_err(bad)?,
        third_party: match c["domainType"].as_str() {
            None => None,
            Some("thirdParty") => Some(true),
            Some("firstParty") => Some(false),
            Some(other) => return Err(bad(format!("an unknown domainType {other}"))),
        },
        kinds,
        methods: methods(&c["requestMethods"]).map_err(bad)?,
        excluded_methods: methods(&c["excludedRequestMethods"])
            .map_err(bad)?
            .unwrap_or(0),
    };
    let a = &value["action"];
    let action = match a["type"].as_str() {
        Some("block") => Action::Block,
        Some("allow") => Action::Allow,
        Some("allowAllRequests") => {
            if kinds & !(Kind::MainFrame.bit() | Kind::SubFrame.bit()) != 0 || include.is_none() {
                return Err(bad(
                    "allowAllRequests is for main_frame and sub_frame alone".into(),
                ));
            }
            Action::AllowAll
        }
        Some("upgradeScheme") => Action::Upgrade,
        Some("redirect") => {
            let r = &a["redirect"];
            Action::Redirect(if let Some(url) = r["url"].as_str() {
                Redirect::Url(url.to_string())
            } else if let Some(path) = r["extensionPath"].as_str() {
                if !path.starts_with('/') {
                    return Err(bad("an extensionPath starts with /".into()));
                }
                Redirect::ExtensionPath(path.to_string())
            } else if let Some(s) = r["regexSubstitution"].as_str() {
                if condition.regex.is_none() {
                    return Err(bad("a regexSubstitution needs a regexFilter".into()));
                }
                Redirect::Substitution(s.to_string())
            } else if r["transform"].is_object() {
                Redirect::Transform(r["transform"].clone())
            } else {
                return Err(bad("a redirect without where to".into()));
            })
        }
        Some("modifyHeaders") => return Err(Unused::Unsupported("changing headers")),
        _ => return Err(bad("an unknown action".into())),
    };
    Ok(Rule {
        id,
        priority,
        action,
        condition,
    })
}

struct Prepared<'a> {
    url: &'a str,
    lower: String,
    host: (usize, usize),
    host_name: String,
    initiator_host: String,
    /// Whether the request goes to another site than the one asking.
    third_party: bool,
    method: u32,
    kind: Kind,
}

impl Condition {
    fn matches(&self, r: &Prepared) -> bool {
        if self.kinds & r.kind.bit() == 0 {
            return false;
        }
        if let Some(m) = self.methods {
            if m & r.method == 0 {
                return false;
            }
        }
        if self.excluded_methods & r.method != 0 {
            return false;
        }
        if self
            .request_domains
            .as_ref()
            .is_some_and(|d| !d.contains(&r.host_name))
            || self
                .excluded_request_domains
                .as_ref()
                .is_some_and(|d| d.contains(&r.host_name))
        {
            return false;
        }
        if self
            .initiator_domains
            .as_ref()
            .is_some_and(|d| r.initiator_host.is_empty() || !d.contains(&r.initiator_host))
            || self
                .excluded_initiator_domains
                .as_ref()
                .is_some_and(|d| !r.initiator_host.is_empty() && d.contains(&r.initiator_host))
        {
            return false;
        }
        if self.third_party.is_some_and(|third| third != r.third_party) {
            return false;
        }
        if let Some(p) = &self.pattern {
            let url = if p.case_sensitive {
                r.url.as_bytes()
            } else {
                r.lower.as_bytes()
            };
            if !p.matches(url, r.host) {
                return false;
            }
        }
        if let Some(re) = &self.regex {
            if !re.is_match(r.url) {
                return false;
            }
        }
        true
    }
}

fn trigram(b: &[u8]) -> u32 {
    (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32
}

/// One extension's rules, indexed by a rare three-letter piece of each pattern, or by its domains.
struct ExtensionRules {
    id: String,
    folder: PathBuf,
    rules: Vec<Rule>,
    pieces: HashMap<u32, Vec<u32>>,
    domains: HashMap<Box<str>, Vec<u32>>,
    always: Vec<u32>,
}

impl ExtensionRules {
    fn index(&mut self) {
        let mut counts: HashMap<u32, u32> = HashMap::new();
        let mut grams: Vec<Vec<u32>> = Vec::with_capacity(self.rules.len());
        for rule in &self.rules {
            let mut mine: Vec<u32> = rule
                .condition
                .pattern
                .iter()
                .flat_map(|p| p.literals())
                .flat_map(|run| run.windows(3).map(trigram).collect::<Vec<_>>())
                .collect();
            mine.sort_unstable();
            mine.dedup();
            for g in &mine {
                *counts.entry(*g).or_default() += 1;
            }
            grams.push(mine);
        }
        for (i, rule) in self.rules.iter().enumerate() {
            let i = i as u32;
            if let Some(d) = &rule.condition.request_domains {
                for name in &d.0 {
                    self.domains.entry(name.clone()).or_default().push(i);
                }
            } else if let Some(g) = grams[i as usize].iter().min_by_key(|g| counts[g]) {
                self.pieces.entry(*g).or_default().push(i);
            } else {
                self.always.push(i);
            }
        }
    }

    /// The best rule matching `r`, as Chrome chooses: highest priority, then allow before block
    /// before upgrade before redirect.
    fn best(&self, r: &Prepared, allowed_document: Option<u32>) -> Option<(u32, u8, &Rule)> {
        let mut candidates: Vec<u32> = Vec::with_capacity(64);
        let lower = r.lower.as_bytes();
        for w in lower.windows(3) {
            if let Some(list) = self.pieces.get(&trigram(w)) {
                candidates.extend(list);
            }
        }
        let mut name = r.host_name.as_str();
        loop {
            if let Some(list) = self.domains.get(name) {
                candidates.extend(list);
            }
            match name.find('.') {
                Some(dot) => name = &name[dot + 1..],
                None => break,
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        candidates.extend(&self.always);
        let mut best: Option<(u32, u8, &Rule)> = None;
        for i in candidates {
            let rule = &self.rules[i as usize];
            let key = (rule.priority, rule.action.rank());
            if best.is_some_and(|(p, k, _)| (p, k) >= key) {
                continue;
            }
            if rule.condition.matches(r) {
                best = Some((key.0, key.1, rule));
            }
        }
        // A page let through whole by allowAllRequests lets through what it asks for at that priority.
        if let Some(priority) = allowed_document {
            if best.is_none_or(|(p, k, _)| (priority, Action::AllowAll.rank()) > (p, k)) {
                return None;
            }
        }
        best
    }

    fn redirect_to(&self, redirect: &Redirect, rule: &Rule, url: &str) -> Option<String> {
        let to = match redirect {
            Redirect::Url(u) => u.clone(),
            // The extension's own file, as Chrome serves it; the engine loads it for the page.
            Redirect::ExtensionPath(p) => format!("chrome-extension://{}{p}", self.id),
            Redirect::Substitution(s) => {
                let re = rule.condition.regex.as_ref()?;
                let caps = re.captures(url)?;
                let mut out = String::new();
                let mut chars = s.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        if let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) {
                            chars.next();
                            out.push_str(caps.get(d as usize).map_or("", |m| m.as_str()));
                            continue;
                        }
                    }
                    out.push(c);
                }
                re.replace(url, out.as_str()).into_owned()
            }
            Redirect::Transform(t) => transform(url, t)?,
        };
        (to != url).then_some(to)
    }
}

/// A URL in its parts, for a redirect's transform.
struct Parts {
    scheme: String,
    user: String,
    host: String,
    port: String,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

fn split(url: &str) -> Option<Parts> {
    let (scheme, rest) = url.split_once("://")?;
    let (rest, fragment) = match rest.split_once('#') {
        Some((r, f)) => (r, Some(f.to_string())),
        None => (rest, None),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((r, q)) => (r, Some(q.to_string())),
        None => (rest, None),
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, String::new()),
    };
    let (user, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (format!("{u}@"), h),
        None => (String::new(), authority),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || hostport.starts_with('[') && h.ends_with(']') => {
            (h.to_string(), p.to_string())
        }
        _ => (hostport.to_string(), String::new()),
    };
    Some(Parts {
        scheme: scheme.to_string(),
        user,
        host,
        port,
        path,
        query,
        fragment,
    })
}

fn transform(url: &str, t: &Value) -> Option<String> {
    let mut p = split(url)?;
    if let Some(s) = t["scheme"].as_str() {
        p.scheme = s.to_string();
    }
    if let Some(h) = t["host"].as_str() {
        p.host = h.to_string();
    }
    if let Some(port) = t["port"].as_str() {
        p.port = port.to_string();
    }
    if let Some(path) = t["path"].as_str() {
        p.path = path.to_string();
    }
    if let Some(q) = t["query"].as_str() {
        p.query = (!q.is_empty()).then(|| q.trim_start_matches('?').to_string());
    }
    if let Some(q) = t.get("queryTransform").filter(|q| q.is_object()) {
        let mut pairs: Vec<(String, String)> = p
            .query
            .as_deref()
            .unwrap_or("")
            .split('&')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (k, v) = s.split_once('=').unwrap_or((s, ""));
                (k.to_string(), v.to_string())
            })
            .collect();
        if let Some(remove) = q["removeParams"].as_array() {
            let remove: Vec<&str> = remove.iter().filter_map(Value::as_str).collect();
            pairs.retain(|(k, _)| !remove.contains(&k.as_str()));
        }
        if let Some(add) = q["addOrReplaceParams"].as_array() {
            for a in add {
                let (Some(k), Some(v)) = (a["key"].as_str(), a["value"].as_str()) else {
                    continue;
                };
                match pairs.iter_mut().find(|(key, _)| key == k) {
                    Some(found) => found.1 = v.to_string(),
                    None if !a["replaceOnly"].as_bool().unwrap_or(false) => {
                        pairs.push((k.to_string(), v.to_string()))
                    }
                    None => {}
                }
            }
        }
        p.query = (!pairs.is_empty()).then(|| {
            pairs
                .iter()
                .map(|(k, v)| {
                    if v.is_empty() {
                        k.clone()
                    } else {
                        format!("{k}={v}")
                    }
                })
                .collect::<Vec<_>>()
                .join("&")
        });
    }
    if let Some(f) = t["fragment"].as_str() {
        p.fragment = (!f.is_empty()).then(|| f.trim_start_matches('#').to_string());
    }
    let mut out = format!("{}://{}{}", p.scheme, p.user, p.host);
    if !p.port.is_empty() {
        out.push(':');
        out.push_str(&p.port);
    }
    out.push_str(&p.path);
    if let Some(q) = p.query {
        out.push('?');
        out.push_str(&q);
    }
    if let Some(f) = p.fragment {
        out.push('#');
        out.push_str(&f);
    }
    Some(out)
}

/// An extension whose rules are to be applied, from the engine's own copy of it.
#[derive(Clone, Debug)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
}

/// What was read from one extension.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Loaded {
    pub id: String,
    pub name: String,
    pub lists: usize,
    pub rules: usize,
    /// Rules LinXTerm does not apply, such as those changing headers.
    pub unsupported: usize,
    /// Rules with an error, passed over.
    pub invalid: usize,
    pub problems: Vec<String>,
}

fn read_extension(e: &Extension, budget: &mut usize) -> (ExtensionRules, Loaded) {
    let mut loaded = Loaded {
        id: e.id.clone(),
        name: e.name.clone(),
        ..Loaded::default()
    };
    let mut rules = ExtensionRules {
        id: e.id.clone(),
        folder: e.folder.clone(),
        rules: Vec::new(),
        pieces: HashMap::new(),
        domains: HashMap::new(),
        always: Vec::new(),
    };
    let manifest: Value =
        match crate::workspace::read_text(&e.folder.join("manifest.json"), 1 << 20)
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        {
            Ok(m) => m,
            Err(problem) => {
                loaded.problems.push(format!("Its manifest: {problem}"));
                return (rules, loaded);
            }
        };
    let resources = manifest["declarative_net_request"]["rule_resources"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for resource in resources
        .iter()
        .filter(|r| r["enabled"].as_bool() == Some(true))
    {
        let (Some(list), Some(path)) = (resource["id"].as_str(), resource["path"].as_str()) else {
            continue;
        };
        if !seen_ids.insert(list.to_string()) {
            continue;
        }
        let relative = path.trim_start_matches('/');
        if relative
            .split(['/', '\\'])
            .any(|p| p == ".." || p.contains(':'))
        {
            loaded
                .problems
                .push(format!("The list {list} is outside the extension."));
            continue;
        }
        let file = e.folder.join(relative);
        let text = match crate::workspace::read_text(&file, MOST_RULESET_BYTES) {
            Ok(t) => t,
            Err(problem) => {
                loaded.problems.push(format!("The list {list}: {problem}"));
                continue;
            }
        };
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
            loaded
                .problems
                .push(format!("The list {list} is not a list of rules."));
            continue;
        };
        loaded.lists += 1;
        for item in &items {
            if *budget == 0 {
                loaded.problems.push(format!(
                    "Only {MOST_RULES} rules are applied across all extensions."
                ));
                break;
            }
            match read_rule(item) {
                Ok(rule) => {
                    rules.rules.push(rule);
                    loaded.rules += 1;
                    *budget -= 1;
                }
                Err(Unused::Unsupported(_)) => loaded.unsupported += 1,
                Err(Unused::Invalid(problem)) => {
                    loaded.invalid += 1;
                    if loaded.problems.len() < 5 {
                        loaded
                            .problems
                            .push(format!("A rule in {list} was passed over: {problem}."));
                    }
                }
            }
        }
    }
    rules.index();
    (rules, loaded)
}

/// The rules of every extension switched on, with the sites a person keeps out of them.
pub struct Engine {
    extensions: Vec<ExtensionRules>,
    unblocked: Domains,
    /// Pages let through whole by allowAllRequests, by their address: per extension, the priority.
    documents: Mutex<VecDeque<(String, usize, u32)>>,
}

impl Engine {
    pub fn build(extensions: &[Extension], unblocked: &[String]) -> (Engine, Vec<Loaded>) {
        let mut budget = MOST_RULES;
        let (rules, loaded): (Vec<_>, Vec<_>) = extensions
            .iter()
            .map(|e| read_extension(e, &mut budget))
            .unzip();
        let unblocked = Domains(
            unblocked
                .iter()
                .map(|d| d.to_ascii_lowercase().into_boxed_str())
                .collect(),
        );
        (
            Engine {
                extensions: rules,
                unblocked,
                documents: Mutex::new(VecDeque::new()),
            },
            loaded,
        )
    }

    pub fn rule_count(&self) -> usize {
        self.extensions.iter().map(|e| e.rules.len()).sum()
    }

    /// What to do with `request`, and which extension and rule said so.
    pub fn decide(&self, request: &Request) -> (Decision, Option<(String, i64)>) {
        let url = request.url;
        let web = ["http://", "https://", "ws://", "wss://"]
            .iter()
            .any(|s| url.len() > s.len() && url[..s.len()].eq_ignore_ascii_case(s));
        if !web || request.initiator.starts_with("chrome-extension:") || url.len() > 64 * 1024 {
            return (Decision::Pass, None);
        }
        let top_host = host_of(request.top);
        if !top_host.is_empty() && self.unblocked.contains(&top_host) {
            return (Decision::Pass, None);
        }
        let initiator_host = host_of(request.initiator);
        let prepared = Prepared {
            url,
            lower: url.to_ascii_lowercase(),
            host: host_span(url),
            host_name: host_of(url),
            third_party: site(&host_of(url))
                != site(if initiator_host.is_empty() {
                    &top_host
                } else {
                    &initiator_host
                }),
            initiator_host,
            method: METHODS
                .iter()
                .position(|m| m.eq_ignore_ascii_case(request.method))
                .map_or(0, |i| 1 << i),
            kind: request.kind,
        };
        let mut redirect: Option<(String, String, i64)> = None;
        // What pages let through whole by allowAllRequests say for this one, per extension.
        let allowed: Vec<Option<u32>> = match self.documents.lock() {
            Ok(d) if request.kind != Kind::MainFrame && !d.is_empty() => (0..self.extensions.len())
                .map(|i| {
                    d.iter()
                        .rev()
                        .find(|(doc, e, _)| *e == i && doc == request.top)
                        .map(|(_, _, p)| *p)
                })
                .collect(),
            _ => vec![None; self.extensions.len()],
        };
        for (index, extension) in self.extensions.iter().enumerate() {
            let allowed = allowed[index];
            let Some((priority, _, rule)) = extension.best(&prepared, allowed) else {
                continue;
            };
            match &rule.action {
                Action::Block => return (Decision::Block, Some((extension.id.clone(), rule.id))),
                Action::Allow => {}
                Action::AllowAll => {
                    if request.kind == Kind::MainFrame {
                        if let Ok(mut d) = self.documents.lock() {
                            if d.len() >= MOST_DOCUMENTS {
                                d.pop_front();
                            }
                            d.push_back((url.to_string(), index, priority));
                        }
                    }
                }
                Action::Upgrade => {
                    if redirect.is_none() {
                        let to = url.split_once(':').and_then(|(scheme, rest)| {
                            if scheme.eq_ignore_ascii_case("http") {
                                Some(format!("https:{rest}"))
                            } else if scheme.eq_ignore_ascii_case("ws") {
                                Some(format!("wss:{rest}"))
                            } else {
                                None
                            }
                        });
                        if let Some(to) = to {
                            redirect = Some((to, extension.id.clone(), rule.id));
                        }
                    }
                }
                Action::Redirect(r) => {
                    if redirect.is_none() {
                        if let Some(to) = extension.redirect_to(r, rule, url) {
                            redirect = Some((to, extension.id.clone(), rule.id));
                        }
                    }
                }
            }
        }
        match redirect {
            Some((to, id, rule)) => (Decision::Redirect(to), Some((id, rule))),
            None => (Decision::Pass, None),
        }
    }

    /// The extension folders this engine was built from.
    pub fn folders(&self) -> Vec<&Path> {
        self.extensions.iter().map(|e| e.folder.as_path()).collect()
    }
}

/// What has been decided since LinXTerm started, for the window.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Stats {
    pub blocked: u64,
    pub redirected: u64,
    pub checked: u64,
    /// Blocked or sent elsewhere, by the site of the page that asked (without www.).
    pub by_site: std::collections::BTreeMap<String, u64>,
    /// The latest blocked or redirected, newest last: the site asked of, what, and the extension.
    pub recent: VecDeque<Recent>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Recent {
    pub host: String,
    pub page: String,
    pub kind: &'static str,
    pub blocked: bool,
    pub extension: String,
    pub rule: i64,
}

static CURRENT: RwLock<Option<Arc<Engine>>> = RwLock::new(None);
static STATS: Mutex<Option<Stats>> = Mutex::new(None);
static UNBLOCKED: RwLock<Option<Domains>> = RwLock::new(None);
static LOADED: Mutex<Vec<Loaded>> = Mutex::new(Vec::new());

/// Puts `engine` in force for the browser's requests, with what was read for it; `None` lets
/// everything through.
pub fn set_current(engine: Option<Engine>, loaded: Vec<Loaded>) {
    if let Ok(mut current) = CURRENT.write() {
        *current = engine.map(Arc::new);
    }
    if let Ok(mut l) = LOADED.lock() {
        *l = loaded;
    }
}

/// What was read for the rules in force, per extension.
pub fn loaded() -> Vec<Loaded> {
    LOADED.lock().map(|l| l.clone()).unwrap_or_default()
}

/// The sites a person keeps out of blocking, each covering the names under it.
pub fn set_unblocked(sites: &[String]) {
    if let Ok(mut u) = UNBLOCKED.write() {
        *u = Some(Domains(
            sites
                .iter()
                .map(|s| s.to_ascii_lowercase().into_boxed_str())
                .collect(),
        ));
    }
}

/// Whether the extensions' rules apply on the page at `top`.
pub fn blocking_on(top: &str) -> bool {
    let host = host_of(top);
    host.is_empty()
        || !UNBLOCKED
            .read()
            .ok()
            .and_then(|u| u.as_ref().map(|d| d.contains(&host)))
            .unwrap_or(false)
}

pub fn current_rules() -> usize {
    CURRENT
        .read()
        .ok()
        .and_then(|c| c.as_ref().map(|e| e.rule_count()))
        .unwrap_or(0)
}

/// Decides one of the browser's requests by the rules in force, and counts it.
pub fn decide_current(request: &Request) -> Decision {
    let engine = CURRENT.read().ok().and_then(|c| c.clone());
    let Some(engine) = engine else {
        return Decision::Pass;
    };
    if !blocking_on(request.top) {
        return Decision::Pass;
    }
    let (decision, by) = engine.decide(request);
    if let Ok(mut stats) = STATS.lock() {
        let stats = stats.get_or_insert_with(Stats::default);
        stats.checked += 1;
        if decision != Decision::Pass {
            if decision == Decision::Block {
                stats.blocked += 1;
            } else {
                stats.redirected += 1;
            }
            let page = host_of(request.top);
            let site = page.strip_prefix("www.").unwrap_or(&page).to_string();
            if stats.by_site.len() < 2000 || stats.by_site.contains_key(&site) {
                *stats.by_site.entry(site).or_default() += 1;
            }
            if stats.recent.len() >= MOST_RECENT {
                stats.recent.pop_front();
            }
            let (extension, rule) = by.unwrap_or_default();
            stats.recent.push_back(Recent {
                host: host_of(request.url),
                page: host_of(request.top),
                kind: request.kind.name(),
                blocked: decision == Decision::Block,
                extension,
                rule,
            });
        }
    }
    decision
}

pub fn stats() -> Stats {
    STATS
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default()
}
