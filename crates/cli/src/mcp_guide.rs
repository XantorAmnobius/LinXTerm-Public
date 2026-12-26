//! The agent guide over MCP: a summary in the instructions, the whole guide, the
//! rules for a saved session and each document as resources, a prompt to work by it, its version
//! in get_capabilities, and a tab's rules in the answers to input there. Agents only read it: no
//! tool writes the guide, as no agent may set its own rules.
//!
//! When the owner turns on "Force agent to look at the guide", the whole guide ends
//! with an access code made from this adapter's own secret and the guide's version, and every tool
//! but get_capabilities, read_guide and accept_guide is refused until the agent hands it back.
//! That shows the agent fetched the guide, not that it follows it: the window's checks still hold.
use linxterm_core::agent_guide::{self, Guide, Place};
use linxterm_core::SessionStore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const GUIDE_URI: &str = "linxterm://guide";
const SESSION_PREFIX: &str = "linxterm://guide/session/";
const DOCUMENT_PREFIX: &str = "linxterm://guide/document/";
pub const PROMPT: &str = "work-with-linxterm-guide";
pub const MOST_WRONG_CODES: u32 = 5;

pub fn tools() -> Vec<Value> {
    vec![
        json!({"name":"read_guide","description":"Read the owner's whole LinXTerm agent guide: LinXTerm's own guidance, the owner's guide, practices, rules and documents. When the owner asks agents to read it first, it ends with an access code for accept_guide.",
            "inputSchema":{"type":"object","properties":{},"required":[],"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}}),
        json!({"name":"accept_guide","description":"Hand back the access code at the end of read_guide's answer, when the owner asks agents to read the guide before using LinXTerm. It is needed again after the guide changes.",
            "inputSchema":{"type":"object","properties":{"code":{"type":"string","maxLength":40}},"required":["code"],"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}}),
    ]
}

/// Why a tool is refused, when the owner asks agents to read the guide first and this one has
/// not handed back the code for the guide as it is now.
pub fn refusal(dir: Option<&Path>, tool: &str, read: Option<&str>) -> Option<String> {
    if agent_guide::BEFORE_READING.contains(&tool) {
        return None;
    }
    let (guide, _) = load(dir);
    if !guide.require_reading || read == Some(guide.fingerprint().as_str()) {
        return None;
    }
    Some(if read.is_some() {
        "The guide has changed since you read it. Call read_guide again, then accept_guide with the code at its end.".to_string()
    } else {
        agent_guide::READING_REQUIRED.to_string()
    })
}

/// The access code's paragraph at the end of the whole guide, when the owner asks for it.
fn code_note(guide: &Guide, secret: &[u8]) -> String {
    if guide.require_reading {
        format!(
            "\n## Access code\nThe owner asks agents to read this whole guide before using LinXTerm. Having read it, call accept_guide with this code: {}\n",
            guide.access_code(secret)
        )
    } else {
        String::new()
    }
}

/// The whole guide, for read_guide.
pub fn read_whole(dir: Option<&Path>, secret: &[u8]) -> Value {
    let (guide, problem) = load(dir);
    let note = problem
        .map(|p| format!("\n\n[The owner's guide could not be read: {p}]\n"))
        .unwrap_or_default();
    json!({"version":guide.fingerprint(),"reading_required":guide.require_reading,
        "text":guide.full_text(None) + &note + &code_note(&guide, secret)})
}

/// The data folder the guide is in, beside the saved sessions.
pub fn directory() -> Option<PathBuf> {
    linxterm_core::default_store_path()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
}

/// The guide as it is now, read again each time so that a change reaches agents; LinXTerm's own
/// part alone, with the reason, when the file cannot be read.
pub fn load(dir: Option<&Path>) -> (Guide, Option<String>) {
    match dir.map(Guide::load) {
        Some(Ok(guide)) => (guide, None),
        Some(Err(e)) => (Guide::default(), Some(e)),
        None => (Guide::default(), None),
    }
}

/// What the instructions carry after the adapter's own text.
pub fn instructions(dir: Option<&Path>) -> String {
    let (guide, problem) = load(dir);
    let mut text = format!("\n\n{}", guide.summary());
    if let Some(problem) = problem {
        text += &format!(
            "\nThe owner's guide could not be read, so only LinXTerm's own part is given: {problem}\n"
        );
    }
    text
}

pub fn capability(dir: Option<&Path>, read: Option<&str>) -> Value {
    let (guide, problem) = load(dir);
    json!({"version":guide.fingerprint(),"resource":GUIDE_URI,"reading_required":guide.require_reading,
        "guide_accepted":guide.require_reading && read == Some(guide.fingerprint().as_str()),"session_rules":format!("{SESSION_PREFIX}{{session_id}}"),
        "rules":guide.rules.iter().filter(|r|r.enabled).count(),"documents":guide.documents.len(),
        "read_only":true,"problem":problem})
}

pub fn resources(dir: Option<&Path>) -> Value {
    let (guide, _) = load(dir);
    let mut list = vec![
        json!({"uri":GUIDE_URI,"name":"agent-guide","title":"LinXTerm agent guide",
        "description":"How to work through LinXTerm here: LinXTerm's own guidance, the owner's guide, practices, rules and documents.",
        "mimeType":"text/markdown"}),
    ];
    for d in &guide.documents {
        list.push(json!({"uri":format!("{DOCUMENT_PREFIX}{}",d.id),"name":format!("guide-document-{}",d.id),
            "title":d.title,"description":"A document the owner offers agents to read.","mimeType":"text/plain"}));
    }
    json!({ "resources": list })
}

pub fn templates() -> Value {
    json!({"resourceTemplates":[{"uriTemplate":format!("{SESSION_PREFIX}{{session_id}}"),"name":"guide-for-session",
        "title":"The agent guide for a saved session",
        "description":"The guide with only the rules for that saved session: its folder, the session itself and its kind of connection.",
        "mimeType":"text/markdown"}]})
}

/// Where a saved session is, for its rules.
pub fn place_of(store: &SessionStore, session: &str) -> Option<Place> {
    let s = store.sessions.iter().find(|s| s.id == session)?;
    Some(Place {
        session: s.id.clone(),
        folder: s.folder.clone(),
        protocol: s.settings.protocol_name().to_ascii_lowercase(),
    })
}

pub fn read(
    dir: Option<&Path>,
    secret: &[u8],
    store: &SessionStore,
    uri: &str,
) -> Result<Value, String> {
    let (guide, problem) = load(dir);
    let note = problem
        .map(|p| format!("\n\n[The owner's guide could not be read: {p}]\n"))
        .unwrap_or_default();
    let (text, mime) = if uri == GUIDE_URI {
        (
            guide.full_text(None) + &note + &code_note(&guide, secret),
            "text/markdown",
        )
    } else if let Some(session) = uri.strip_prefix(SESSION_PREFIX) {
        let place = place_of(store, session).ok_or("There is no saved session with that id.")?;
        (guide.full_text(Some(&place)) + &note, "text/markdown")
    } else if let Some(id) = uri.strip_prefix(DOCUMENT_PREFIX) {
        let (title, text) = guide.document_text(id)?;
        (format!("{title}\n\n{text}"), "text/plain")
    } else {
        return Err("Unknown resource.".into());
    };
    Ok(json!({"contents":[{"uri":uri,"mimeType":mime,"text":text}]}))
}

pub fn prompts() -> Value {
    json!({"prompts":[{"name":PROMPT,"title":"Work following the LinXTerm guide",
        "description":"Starts work with the owner's LinXTerm agent guide: LinXTerm's own guidance, the owner's guide, practices and rules."}]})
}

pub fn prompt(dir: Option<&Path>, name: &str) -> Result<Value, String> {
    if name != PROMPT {
        return Err("Unknown prompt.".into());
    }
    let (guide, _) = load(dir);
    let text = format!(
        "Work through LinXTerm following the owner's guide below. Before acting in a tab, read the rules for its session \
         (they also come with LinXTerm's answers to input there), and stop and ask when the guide and the task disagree.\n\n{}",
        guide.full_text(None)
    );
    Ok(json!({"description":"Work following the LinXTerm guide",
        "messages":[{"role":"user","content":{"type":"text","text":text}}]}))
}

/// A tab's rules for an answer to input there; none when no rule applies.
pub fn rules(dir: Option<&Path>, place: &Place) -> Option<Value> {
    let (guide, _) = load(dir);
    let brief = guide.rules_brief(place);
    (!brief.is_empty()).then(|| json!(brief))
}
