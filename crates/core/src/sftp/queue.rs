//! Transfers waiting their turn on one file connection, which runs one job at a time.
use super::{Job, Operation, SftpConnection, Snapshot};
use serde::Serialize;
use serde_json::Value;
use std::time::{Duration, Instant};

const MOST_ITEMS: usize = 500;
/// Finished items kept for reading once this many have piled up, oldest removed first.
const MOST_FINISHED: usize = 100;
/// The file list refreshes after each transfer, and needs a free moment to do so.
const SETTLE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Waiting,
    Running,
    Complete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueItem {
    pub id: u64,
    pub label: String,
    pub direction: &'static str,
    pub state: ItemState,
    pub message: String,
    pub job_id: u64,
    pub transferred_text: String,
    pub total_text: Option<String>,
    pub completed: u64,
    pub skipped: u64,
    /// Items a folder or batch transfer left out, such as links: a move deletes nothing unless
    /// this and `skipped` are both zero.
    pub not_copied: u64,
    /// Came back from an earlier connection, or LinXTerm's last run.
    pub restored: bool,
    #[serde(skip)]
    operation: Value,
    /// Stopped because the connection went, not by a person or a refusal: still to be done.
    #[serde(skip)]
    interrupted: bool,
}

/// What the queue needs from a connection, so that it can be tested without one.
pub trait QueueLink {
    fn state(&self) -> Snapshot;
    fn submit_operation(&self, operation: Operation) -> Result<u64, String>;
}

impl QueueLink for SftpConnection {
    fn state(&self) -> Snapshot {
        self.snapshot()
    }
    fn submit_operation(&self, operation: Operation) -> Result<u64, String> {
        self.submit(operation)
    }
}

#[derive(Debug, Default)]
pub struct TransferQueue {
    items: Vec<QueueItem>,
    next_id: u64,
    paused: bool,
    settle_until: Option<Instant>,
}

fn leaf(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .to_string()
}

fn describe(operation: &Value) -> Result<(String, &'static str), String> {
    let text = |key: &str| operation[key].as_str().unwrap_or("").to_string();
    let many = |key: &str, one: &str| {
        let count = operation[key].as_array().map_or(0, Vec::len);
        if count == 1 {
            leaf(operation[key][0].as_str().unwrap_or(""))
        } else {
            format!("{count} {one}")
        }
    };
    Ok(match operation["op"].as_str().unwrap_or("") {
        "upload" => (leaf(&text("local")), "upload"),
        "upload_batch" => (many("locals", "items"), "upload"),
        "download" | "download_folder" => (leaf(&text("remote")), "download"),
        "download_batch" => (many("remotes", "items"), "download"),
        _ => return Err("Only transfers can wait in the queue.".into()),
    })
}

fn parse(operation: &Value) -> Result<Operation, String> {
    serde_json::from_value(operation.clone()).map_err(|error| error.to_string())
}

impl TransferQueue {
    pub fn add(&mut self, operation: Value) -> Result<u64, String> {
        let (label, direction) = describe(&operation)?;
        parse(&operation)?.validate()?;
        if self.items.len() >= MOST_ITEMS {
            return Err(format!(
                "The queue holds up to {MOST_ITEMS} transfers. Wait for some to finish."
            ));
        }
        self.next_id += 1;
        self.items.push(QueueItem {
            id: self.next_id,
            label,
            direction,
            state: ItemState::Waiting,
            message: String::new(),
            job_id: 0,
            transferred_text: "0".into(),
            total_text: None,
            completed: 0,
            skipped: 0,
            not_copied: 0,
            restored: false,
            operation,
            interrupted: false,
        });
        Ok(self.next_id)
    }

    /// What is still to be done, to keep for when this session connects again: waiting and
    /// running transfers, and those the connection broke off. Finished, refused and cancelled
    /// ones are not kept.
    pub fn unfinished(&self) -> Vec<Value> {
        self.items
            .iter()
            .filter(|item| {
                matches!(item.state, ItemState::Waiting | ItemState::Running)
                    || (item.state == ItemState::Failed && item.interrupted)
            })
            .map(|item| item.operation.clone())
            .collect()
    }

    /// Puts kept transfers back, waiting, with the queue paused: nothing runs until a person
    /// resumes it. Ones no longer valid are dropped. Returns how many came back.
    pub fn restore(&mut self, operations: Vec<Value>) -> usize {
        let mut restored = 0;
        for operation in operations {
            if self.add(operation).is_ok() {
                if let Some(item) = self.items.last_mut() {
                    item.restored = true;
                }
                restored += 1;
            }
        }
        if restored > 0 {
            self.paused = true;
        }
        restored
    }

    /// Advances the queue: notes progress, finishes the running item and starts the next one.
    pub fn step(&mut self, link: &dyn QueueLink, now: Instant) {
        let state = link.state();
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.state == ItemState::Running)
        {
            let current = (state.job.id == item.job_id).then_some(&state.job);
            match current.or(state
                .last_transfer
                .as_ref()
                .filter(|job| job.id == item.job_id))
            {
                Some(job) => {
                    update(item, job);
                    if item.state == ItemState::Running {
                        return;
                    }
                    self.settle_until = Some(now + SETTLE);
                    self.trim();
                    return;
                }
                None if state.phase == "busy" => return,
                None => {
                    item.state = ItemState::Failed;
                    item.interrupted = true;
                    item.message =
                        "The file connection ended before this finished. Try again continues it."
                            .into();
                }
            }
        }
        if self.paused || state.phase != "ready" {
            return;
        }
        if self.settle_until.is_some_and(|until| now < until) {
            return;
        }
        self.settle_until = None;
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.state == ItemState::Waiting)
        else {
            return;
        };
        let operation = match parse(&item.operation) {
            Ok(operation) => operation,
            Err(error) => {
                item.state = ItemState::Failed;
                item.message = error;
                return;
            }
        };
        // Refused only because the connection became busy, so this item simply stays waiting.
        if let Ok(job) = link.submit_operation(operation) {
            item.state = ItemState::Running;
            item.job_id = job;
            item.transferred_text = "0".into();
            item.total_text = None;
            item.message.clear();
        }
    }

    /// The connection is gone: what was running cannot be finished by it.
    pub fn connection_lost(&mut self) {
        for item in &mut self.items {
            if item.state == ItemState::Running {
                item.state = ItemState::Failed;
                item.interrupted = true;
                item.message =
                    "The file connection ended before this finished. Try again continues it."
                        .into();
            }
        }
    }

    fn position(&self, id: u64) -> Result<usize, String> {
        self.items
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| "This transfer is no longer in the queue.".to_string())
    }

    /// Moves a waiting item past its neighbours that are also waiting.
    pub fn shift(&mut self, id: u64, earlier: bool) -> Result<(), String> {
        let at = self.position(id)?;
        if self.items[at].state != ItemState::Waiting {
            return Err("Only a waiting transfer can be moved.".into());
        }
        let other = if earlier {
            self.items[..at]
                .iter()
                .rposition(|item| item.state == ItemState::Waiting)
        } else {
            self.items[at + 1..]
                .iter()
                .position(|item| item.state == ItemState::Waiting)
                .map(|offset| at + 1 + offset)
        };
        if let Some(other) = other {
            self.items.swap(at, other);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: u64) -> Result<(), String> {
        let at = self.position(id)?;
        if self.items[at].state == ItemState::Running {
            return Err("Cancel a running transfer before removing it.".into());
        }
        self.items.remove(at);
        Ok(())
    }

    /// Again: a single file the connection broke off continues from its kept part, and
    /// anything else starts from the beginning.
    pub fn retry(&mut self, id: u64) -> Result<(), String> {
        let at = self.position(id)?;
        if !matches!(
            self.items[at].state,
            ItemState::Failed | ItemState::Cancelled
        ) {
            return Err("Only a failed or cancelled transfer can be tried again.".into());
        }
        let mut item = self.items.remove(at);
        item.state = ItemState::Waiting;
        item.message.clear();
        item.job_id = 0;
        item.transferred_text = "0".into();
        item.total_text = None;
        item.completed = 0;
        item.skipped = 0;
        item.interrupted = false;
        self.items.push(item);
        Ok(())
    }

    pub fn clear_finished(&mut self) {
        self.items
            .retain(|item| matches!(item.state, ItemState::Waiting | ItemState::Running));
    }

    /// Returns whether a transfer is running, which the caller then cancels.
    pub fn cancel_all(&mut self) -> bool {
        let mut running = false;
        for item in &mut self.items {
            match item.state {
                ItemState::Waiting => {
                    item.state = ItemState::Cancelled;
                    item.message = "Cancelled before it started.".into();
                }
                ItemState::Running => running = true,
                _ => {}
            }
        }
        running
    }

    /// The job an item became, or 0 while it is still waiting.
    pub fn job_of(&self, id: u64) -> u64 {
        self.items
            .iter()
            .find(|item| item.id == id)
            .map_or(0, |item| item.job_id)
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn view(&self) -> Value {
        let waiting = self
            .items
            .iter()
            .filter(|item| item.state == ItemState::Waiting)
            .count();
        serde_json::json!({"items":self.items,"paused":self.paused,"waiting":waiting})
    }

    fn trim(&mut self) {
        let finished =
            |item: &QueueItem| !matches!(item.state, ItemState::Waiting | ItemState::Running);
        let mut extra = self
            .items
            .iter()
            .filter(|item| finished(item))
            .count()
            .saturating_sub(MOST_FINISHED);
        self.items.retain(|item| {
            if extra > 0 && finished(item) {
                extra -= 1;
                false
            } else {
                true
            }
        });
    }
}

fn update(item: &mut QueueItem, job: &Job) {
    item.transferred_text = job.transferred_text.clone();
    item.total_text = job.total_text.clone();
    item.completed = job.completed;
    item.skipped = job.skipped;
    item.not_copied = job.not_copied;
    match job.state.as_str() {
        "complete" => {
            item.state = ItemState::Complete;
            item.message = job.message.clone();
        }
        "cancelled" => {
            item.state = ItemState::Cancelled;
            item.message = job.message.clone();
        }
        "error" => {
            item.state = ItemState::Failed;
            item.message = job.message.clone();
            item.interrupted = job.interrupted;
        }
        _ => {}
    }
}
