//! Database connections for a Database session: PostgreSQL, MariaDB or MySQL, SQL Server, Oracle
//! (with Oracle's client library, downloaded when a person first needs it) and SQLite. One connection is owned by one thread, as the file connections
//! are, and answers requests one at a time: the objects below a place in the tree, or a query's
//! results. Results are bounded in rows, cell length and bytes. A password is kept in memory only
//! while the tab is connected, to stop a query and to use another database, and is never written
//! unless the session keeps it in the system vault. Nothing connects until a person (or an agent with a grant) asks.
mod mysql;
pub mod objects;
pub mod oracle_client;
mod oracledb;
mod postgres;
pub mod rows;
pub mod sql;
mod sqlite;
mod sqlserver;
pub mod tls;
mod tunnel;
pub mod view;

use crate::{Session, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

pub type Result<T> = std::result::Result<T, String>;

/// The engines a Database session names.
pub const ENGINES: &[(&str, &str, u16)] = &[
    ("postgresql", "PostgreSQL", 5432),
    ("mysql", "MariaDB or MySQL", 3306),
    ("sqlserver", "SQL Server", 1433),
    ("sqlite", "SQLite", 0),
    ("oracle", "Oracle", 1521),
    ("cockroachdb", "CockroachDB", 26257),
    ("yugabytedb", "YugabyteDB", 5433),
    ("redshift", "Amazon Redshift", 5439),
    ("tidb", "TiDB", 4000),
    ("singlestore", "SingleStore", 3306),
];
/// Engines this build can connect to.
pub const CONNECTABLE: &[&str] = &[
    "postgresql",
    "mysql",
    "sqlserver",
    "sqlite",
    "oracle",
    "cockroachdb",
    "yugabytedb",
    "redshift",
    "tidb",
    "singlestore",
];
/// Engines that speak another's protocol: once connected, each is that engine for
/// the tree, queries, the object editor and editing rows. Their catalogs can differ in places.
pub const SPEAKS: &[(&str, &str)] = &[
    ("cockroachdb", "postgresql"),
    ("yugabytedb", "postgresql"),
    ("redshift", "postgresql"),
    ("tidb", "mysql"),
    ("singlestore", "mysql"),
];

/// The engine whose protocol and SQL `engine` uses.
pub fn protocol(engine: &str) -> &str {
    SPEAKS
        .iter()
        .find(|(e, _)| *e == engine)
        .map_or(engine, |(_, p)| p)
}

/// Rows a query keeps of each result unless asked for fewer, and the most it may ask for.
pub const DEFAULT_ROWS: usize = 1000;
pub const MOST_ROWS: usize = 100_000;
/// A cell longer than this is cut, and says so.
pub const MOST_CELL: usize = 64 * 1024;
/// All the results of one query together.
pub const MOST_BYTES: usize = 64 * 1024 * 1024;
const MOST_SETS: usize = 64;
const MOST_SQL: usize = 1024 * 1024;
const CONNECT_WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    /// The engine's own name for the type, where it says one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResultSet {
    pub columns: Vec<Column>,
    /// Each cell as text; None is SQL NULL.
    pub rows: Vec<Vec<Option<String>>>,
    /// Rows a statement changed, for one that returns none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected: Option<u64>,
    /// More rows were there than were kept.
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct QueryResult {
    pub job_id: u64,
    pub sets: Vec<ResultSet>,
    pub elapsed_ms: u64,
    /// Notices and warnings the server sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<String>,
}

/// One object in the tree: a database, a schema, a folder of tables, a table, a column.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Node {
    /// database, schema, folder, table, view, procedure, function, column, index, trigger.
    pub kind: String,
    pub name: String,
    /// Where it is: the names from the top of the tree down to it.
    pub path: Vec<String>,
    pub has_children: bool,
    /// A column's type, or what a folder holds.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Challenge {
    pub id: u64,
    pub kind: String,
    pub prompt: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Job {
    pub id: u64,
    /// children, query or use_database.
    pub kind: String,
    /// running, complete, cancelled or error.
    pub state: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    /// connecting, password, ready, closed or error.
    pub phase: String,
    pub message: String,
    pub engine: String,
    /// The server's own description of itself, such as its version.
    pub server: String,
    pub user: String,
    /// The database in use.
    pub database: String,
    pub read_only: bool,
    /// A transaction LinXTerm began is open: changes are kept only when it is committed.
    pub in_transaction: bool,
    /// Whether the connection is encrypted, and whether its certificate was trusted.
    pub security: String,
    pub challenge: Option<Challenge>,
    pub job: Job,
}

/// What a connection is asked to do.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
// A table's two designs make one request larger than the rest; requests are few and short-lived.
#[allow(clippy::large_enum_variant)]
pub enum Request {
    /// The objects below `path`; an empty path is the top of the tree.
    Children {
        #[serde(default)]
        path: Vec<String>,
    },
    /// Runs one or more statements; each result keeps at most `max_rows` rows.
    Query {
        sql: String,
        #[serde(default)]
        max_rows: Option<usize>,
        /// Starts a transaction first unless one is open, so that nothing is kept until a commit.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        begin: bool,
        /// Only to read: refused when it may change data, and run with the server told to refuse
        /// changes where the engine can be. For an agent without input permission.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reading: bool,
    },
    /// Works in another database on the same server from now on.
    UseDatabase { name: String },
    /// Ends the open transaction, keeping its changes or undoing them.
    Transaction { commit: bool },
    /// An object's definition, or a table's design and the statement that would make it.
    Object { path: Vec<String>, kind: String },
    /// Saves a code object's new definition, if it is still as it was when opened (`expected`).
    SaveCode {
        path: Vec<String>,
        kind: String,
        text: String,
        expected: String,
    },
    /// Changes a table from `before` (as it was opened) to `after` (as the designer has it).
    AlterTable {
        path: Vec<String>,
        before: objects::TableDesign,
        after: objects::TableDesign,
    },
    /// Undoes a change made from this tab, if the object is still as that change left it.
    Undo { change: u64 },
    /// Writes the grid's changes to a table's rows, in the tab's transaction. The
    /// design is the table's as read when it was opened for editing.
    EditRows {
        path: Vec<String>,
        design: objects::TableDesign,
        edits: Vec<rows::RowEdit>,
    },
}

impl Request {
    fn kind(&self) -> &'static str {
        match self {
            Self::Children { .. } => "children",
            Self::Query { .. } => "query",
            Self::UseDatabase { .. } => "use_database",
            Self::Transaction { .. } => "transaction",
            Self::Object { .. } => "object",
            Self::SaveCode { .. } => "save_code",
            Self::AlterTable { .. } => "alter_table",
            Self::Undo { .. } => "undo",
            Self::EditRows { .. } => "edit_rows",
        }
    }
    /// Whether the request changes an object, as a script that changes data does.
    pub fn changes_objects(&self) -> bool {
        matches!(
            self,
            Self::SaveCode { .. } | Self::AlterTable { .. } | Self::Undo { .. }
        )
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::Children { path } => {
                if path.len() > 8 || path.iter().any(|p| p.len() > 1024 || p.contains('\0')) {
                    return Err("That place in the tree cannot be shown.".into());
                }
            }
            Self::Query {
                sql,
                max_rows,
                begin,
                reading,
            } => {
                if *begin && *reading {
                    return Err("A script that is only to read starts no transaction.".into());
                }
                if sql.trim().is_empty() {
                    return Err("Write a query first.".into());
                }
                if sql.len() > MOST_SQL || sql.contains('\0') {
                    return Err("A query may be up to 1 MiB of text.".into());
                }
                if max_rows.is_some_and(|n| n == 0 || n > MOST_ROWS) {
                    return Err(format!("Keep from 1 to {MOST_ROWS} rows of each result."));
                }
            }
            Self::UseDatabase { name } => {
                if name.is_empty() || name.len() > 256 || name.contains('\0') {
                    return Err("Choose a database.".into());
                }
            }
            Self::Transaction { .. } | Self::Undo { .. } => {}
            Self::Object { path, kind } | Self::SaveCode { path, kind, .. } => {
                if path.is_empty()
                    || path.len() > 8
                    || path.iter().any(|p| p.len() > 1024 || p.contains('\0'))
                    || kind.is_empty()
                    || kind.len() > 32
                {
                    return Err("Choose an object in the tree.".into());
                }
                if let Self::SaveCode { text, expected, .. } = self {
                    if text.len() > objects::MOST_TEXT || expected.len() > objects::MOST_TEXT {
                        return Err("A definition may be up to 1 MiB of text.".into());
                    }
                }
            }
            Self::AlterTable { path, .. } | Self::EditRows { path, .. } => {
                if path.is_empty()
                    || path.len() > 8
                    || path.iter().any(|p| p.len() > 1024 || p.contains('\0'))
                {
                    return Err("Choose a table in the tree.".into());
                }
            }
        }
        Ok(())
    }
}

/// What a person typed in a cell is cut to fit, and says so.
pub(crate) fn cell(text: String) -> String {
    if text.len() <= MOST_CELL {
        return text;
    }
    let mut end = MOST_CELL;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} bytes in all)", &text[..end], text.len())
}

/// Collects one query's results within the limits.
pub(crate) struct Collector {
    pub result: QueryResult,
    pub max_rows: usize,
    bytes: usize,
}
impl Collector {
    fn new(job_id: u64, max_rows: usize) -> Self {
        Self {
            result: QueryResult {
                job_id,
                ..Default::default()
            },
            max_rows,
            bytes: 0,
        }
    }
    /// Starts a result with these columns.
    pub fn begin(&mut self, columns: Vec<Column>) -> Result<()> {
        if self.result.sets.len() >= MOST_SETS {
            return Err(format!("A query may give up to {MOST_SETS} results."));
        }
        self.result.sets.push(ResultSet {
            columns,
            ..Default::default()
        });
        Ok(())
    }
    /// Keeps a row; false once this result has all the rows it keeps.
    pub fn row(&mut self, row: Vec<Option<String>>) -> bool {
        let set = match self.result.sets.last_mut() {
            Some(set) => set,
            None => return false,
        };
        if set.rows.len() >= self.max_rows || self.bytes >= MOST_BYTES {
            set.truncated = true;
            return false;
        }
        let row: Vec<Option<String>> = row.into_iter().map(|c| c.map(cell)).collect();
        self.bytes += row
            .iter()
            .map(|c| c.as_ref().map_or(1, String::len) + 8)
            .sum::<usize>();
        set.rows.push(row);
        true
    }
    /// A statement that returned no rows changed this many.
    pub fn affected(&mut self, count: u64) {
        if self.result.sets.len() < MOST_SETS {
            self.result.sets.push(ResultSet {
                affected: Some(count),
                ..Default::default()
            });
        }
    }
    pub fn message(&mut self, text: String) {
        if self.result.messages.len() < 200 {
            self.result.messages.push(cell(text));
        }
    }
}

/// How a running request is stopped from outside the connection's thread.
pub(crate) enum Canceller {
    Postgres(tokio_postgres::CancelToken),
    MySql(Box<mysql_async::Opts>, u32),
    Sqlite(rusqlite::InterruptHandle),
    /// Oracle's client breaks the running call when asked from another thread.
    Oracle(Arc<::oracle::Connection>),
    /// The running request watches for the stop itself.
    Signal,
}

#[derive(Default)]
struct Inner {
    snapshot: Snapshot,
    answer: Option<oneshot::Sender<Zeroizing<String>>>,
    results: Vec<Arc<QueryResult>>,
    children: Vec<(u64, Arc<Vec<Node>>)>,
    objects: Vec<(u64, Arc<objects::Definition>)>,
    /// How the last requests ended, for a window that was not looking when one did.
    ended: std::collections::VecDeque<Job>,
    /// Changes made from this tab, newest last, kept so that they can be undone.
    changes: Vec<objects::Change>,
    next_change: u64,
    canceller: Option<Canceller>,
}

pub(crate) struct Shared {
    inner: Mutex<Inner>,
    stop: AtomicBool,
    cancel: AtomicBool,
    next_id: AtomicU64,
    wake: tokio::sync::Notify,
    stop_asked: tokio::sync::Notify,
}
impl Shared {
    /// Waits until a person asks the running request to stop.
    pub(crate) async fn cancel_requested(&self) {
        loop {
            let notified = self.stop_asked.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.cancelled() {
                return;
            }
            notified.await;
        }
    }
    fn update(&self, change: impl FnOnce(&mut Snapshot)) {
        change(&mut self.inner.lock().unwrap().snapshot);
    }
    pub(crate) fn set_canceller(&self, canceller: Option<Canceller>) {
        self.inner.lock().unwrap().canceller = canceller;
    }
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst) || self.stop.load(Ordering::SeqCst)
    }
    async fn stopped(&self) {
        loop {
            let notified = self.wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
    async fn ask(&self, kind: &str, prompt: &str) -> Result<Zeroizing<String>> {
        let (tx, rx) = oneshot::channel();
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut inner = self.inner.lock().unwrap();
            inner.answer = Some(tx);
            inner.snapshot.phase = "password".into();
            inner.snapshot.message = prompt.into();
            inner.snapshot.challenge = Some(Challenge {
                id,
                kind: kind.into(),
                prompt: prompt.into(),
            });
        }
        let answer = tokio::select! {
            _ = self.stopped() => Err("Disconnected.".to_string()),
            answer = tokio::time::timeout(Duration::from_secs(300), rx) => match answer {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(_)) => Err("Sign-in was cancelled.".to_string()),
                Err(_) => Err("Sign-in timed out.".to_string()),
            },
        };
        self.update(|s| {
            s.challenge = None;
            s.phase = "connecting".into();
        });
        answer
    }
}

/// What the connection needs to sign in: the session's settings, and a password if one is known.
#[derive(Clone)]
pub(crate) struct Target {
    pub engine: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: String,
    pub tls: String,
    pub read_only: bool,
    pub remember: bool,
    /// How to sign in: empty for an account and password; integrated or windows for SQL Server.
    pub auth: String,
    /// A port on this computer's loopback address that an SSH tunnel forwards to the server; the
    /// server's own name is still used for its certificate.
    pub via: Option<u16>,
}

/// Where a Database session's password is kept in the system vault, when it is kept.
pub fn password_key(engine: &str, host: &str, port: u16, user: &str) -> String {
    format!(
        "database:{engine}:{user}@{}:{port}",
        host.trim_matches(['[', ']']).to_lowercase()
    )
}

pub(crate) enum Live {
    Postgres(postgres::Live),
    MySql(mysql::Live),
    SqlServer(Box<sqlserver::Live>),
    Oracle(Box<oracledb::Live>),
    Sqlite(sqlite::Live),
}

impl Live {
    async fn children(&mut self, path: &[String]) -> Result<Vec<Node>> {
        match self {
            Self::Postgres(l) => l.children(path).await,
            Self::MySql(l) => l.children(path).await,
            Self::SqlServer(l) => l.children(path).await,
            Self::Oracle(l) => l.children(path),
            Self::Sqlite(l) => l.children(path),
        }
    }
    async fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        match self {
            Self::Postgres(l) => l.query(shared, sql, out).await,
            Self::MySql(l) => l.query(shared, sql, out).await,
            Self::SqlServer(l) => l.query(shared, sql, out).await,
            Self::Oracle(l) => l.query(shared, sql, out),
            Self::Sqlite(l) => l.query(shared, sql, out),
        }
    }
    /// Runs a script that is only to read. `sql::needs_input` has found no change in it, but a function
    /// it calls could make one, so the server refuses changes meanwhile. Not everywhere: MySQL cannot in
    /// a transaction that is open already, nor Oracle, and SQL Server's functions change no data.
    async fn query_reading(
        &mut self,
        engine: &str,
        shared: &Shared,
        sql: &str,
        out: &mut Collector,
    ) -> Result<()> {
        if sql::needs_input(engine, sql) {
            return Err("This script may change data, and only reading was asked for.".into());
        }
        let undo = match self {
            Self::Postgres(l) => l.refuse_changes().await?,
            Self::MySql(l) => l.refuse_changes().await,
            Self::Sqlite(l) => l.refuse_changes()?,
            Self::SqlServer(l) => return l.query_reading(shared, sql, out).await,
            Self::Oracle(l) => return l.query_reading(shared, sql, out),
        };
        let ran = self.query(shared, sql, out).await;
        shared.set_canceller(None);
        if let Some(undo) = undo {
            self.execute(undo).await.map_err(|e| {
                format!("The connection still refuses changes, connect again to change data: {e}")
            })?;
        }
        ran
    }
    /// Runs one statement of LinXTerm's own, such as BEGIN or COMMIT.
    async fn execute(&mut self, sql: &str) -> Result<()> {
        match self {
            Self::Postgres(l) => l.execute(sql).await,
            Self::MySql(l) => l.execute(sql).await,
            Self::SqlServer(l) => l.execute(sql).await,
            Self::Oracle(l) => l.execute(sql),
            Self::Sqlite(l) => l.execute(sql),
        }
    }
    /// Whether a transaction is open, where the engine says so; None where it does not.
    fn in_transaction(&self) -> Option<bool> {
        match self {
            Self::Sqlite(l) => Some(l.in_transaction()),
            Self::Oracle(l) => Some(l.in_transaction()),
            _ => None,
        }
    }
    fn begin_statement(&self) -> &'static str {
        match self {
            Self::MySql(_) => "START TRANSACTION",
            Self::SqlServer(_) => "BEGIN TRANSACTION",
            _ => "BEGIN",
        }
    }
    /// An object's definition, or a table's design.
    async fn definition(
        &mut self,
        engine: &str,
        path: &[String],
        kind: &str,
    ) -> Result<objects::Definition> {
        if !objects::readable(engine, kind) {
            return Err(match engine {
                "sqlserver" | "sqlite" => format!("LinXTerm does not read a {kind}'s definition."),
                _ => objects::not_yet(engine),
            });
        }
        let place = objects::place(engine, path)?;
        match self {
            Self::SqlServer(l) => l.definition(&place, path, kind).await,
            Self::Sqlite(l) => l.definition(&place, path, kind),
            Self::Oracle(l) => l.definition(&place, path, kind),
            Self::Postgres(l) => l.definition(&place, path, kind).await,
            Self::MySql(l) => l.definition(&place, path, kind).await,
        }
    }
    /// Runs a change's statements in one transaction, kept only if every one succeeds.
    /// `in_database` runs them in the object's own database, as a code object's definition needs.
    async fn apply(
        &mut self,
        place: &objects::Place,
        statements: &[String],
        in_database: bool,
    ) -> Result<()> {
        match self {
            Self::SqlServer(l) => l.apply(&place.database, statements, in_database).await,
            Self::Sqlite(l) => l.apply(statements),
            Self::Oracle(l) => l.apply(&place.schema, statements, in_database),
            Self::Postgres(l) => {
                // A function's or procedure's name in the tree carries its arguments.
                let base = place.name.split('(').next().unwrap_or("");
                let guard = (in_database && place.name.contains('('))
                    .then_some((place.schema.as_str(), base));
                l.apply(statements, guard).await
            }
            Self::MySql(l) => l.apply(&place.database, statements, in_database).await,
        }
    }
    /// The errors the engine found in a code object it kept anyway (Oracle).
    fn errors(&self, place: &objects::Place, kind: &str) -> Vec<String> {
        match self {
            Self::Oracle(l) => l.errors(place, kind),
            _ => Vec::new(),
        }
    }
    fn database(&self) -> String {
        match self {
            Self::Postgres(l) => l.database.clone(),
            Self::MySql(l) => l.database.clone(),
            Self::SqlServer(l) => l.database.clone(),
            Self::Oracle(l) => l.database.clone(),
            Self::Sqlite(_) => "main".into(),
        }
    }
}

/// One database connection. Dropping it ends the connection and its thread.
pub struct DbConnection {
    shared: Arc<Shared>,
    requests: mpsc::UnboundedSender<(u64, Request)>,
    worker: Option<std::thread::JoinHandle<()>>,
}

fn target_of(session: &Session) -> Result<Target> {
    let Settings::Database {
        engine,
        username,
        database,
        tls,
        read_only,
        remember_password,
        auth,
        ..
    } = &session.settings
    else {
        return Err("This is not a Database session.".into());
    };
    if !CONNECTABLE.contains(&engine.as_str()) {
        let name = ENGINES
            .iter()
            .find(|e| e.0 == engine)
            .map_or(engine.as_str(), |e| e.1);
        return Err(format!("LinXTerm does not connect to {name} yet."));
    }
    Ok(Target {
        engine: protocol(engine).to_string(),
        host: session.host.clone(),
        port: session.port,
        user: username.clone(),
        database: database.clone(),
        tls: tls.clone(),
        read_only: *read_only,
        remember: *remember_password,
        auth: auth.clone(),
        via: None,
    })
}

impl DbConnection {
    /// Starts connecting. `password` is used if the engine asks for one; otherwise it is asked for.
    /// `tunnel` is the saved SSH session to go through, and the known-hosts file to check it with.
    pub fn connect(
        session: &Session,
        password: Option<Zeroizing<String>>,
        tunnel: Option<(Session, Option<std::path::PathBuf>)>,
    ) -> Result<Self> {
        session.validate()?;
        let target = target_of(session)?;
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner::default()),
            stop: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            next_id: AtomicU64::new(0),
            wake: tokio::sync::Notify::new(),
            stop_asked: tokio::sync::Notify::new(),
        });
        shared.update(|s| {
            s.phase = "connecting".into();
            s.engine = target.engine.clone();
            s.user = target.user.clone();
            s.database = target.database.clone();
            s.read_only = target.read_only;
            s.message = if target.engine == "sqlite" {
                format!("Opening {}…", target.database)
            } else {
                format!("Connecting to {}:{}…", target.host, target.port)
            };
        });
        let (requests, receiver) = mpsc::unbounded_channel();
        let owner = shared.clone();
        let worker = std::thread::Builder::new()
            .name("linxterm-database".into())
            .spawn(move || {
                let outcome = crate::contained(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|runtime| {
                            runtime.block_on(run(&owner, target, password, tunnel, receiver))
                        })
                });
                let stopped = owner.stop.load(Ordering::SeqCst);
                owner.set_canceller(None);
                owner.update(|s| {
                    s.challenge = None;
                    match outcome {
                        Ok(()) => {
                            s.phase = "closed".into();
                            s.message = "Disconnected.".into();
                        }
                        Err(_) if stopped => {
                            s.phase = "closed".into();
                            s.message = "Disconnected.".into();
                        }
                        Err(error) => {
                            s.phase = "error".into();
                            s.message = error;
                        }
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            shared,
            requests,
            worker: Some(worker),
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.inner.lock().unwrap().snapshot.clone()
    }
    /// Answers the password the connection asked for.
    pub fn respond(&self, id: u64, value: Zeroizing<String>) -> Result<()> {
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.snapshot.challenge.as_ref().map(|c| c.id) != Some(id) {
            return Err("That question is no longer asked.".into());
        }
        let sender = inner
            .answer
            .take()
            .ok_or("That question is no longer asked.")?;
        let _ = sender.send(value);
        Ok(())
    }
    /// Starts a request; its result is fetched by its job id.
    pub fn submit(&self, request: Request) -> Result<u64> {
        request.validate()?;
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.snapshot.phase != "ready" {
            return Err(match inner.snapshot.phase.as_str() {
                "connecting" | "password" => "Wait until the connection is made.".to_string(),
                _ => "Connect first.".to_string(),
            });
        }
        if inner.snapshot.job.state == "running" {
            return Err("Wait for the current request to finish, or stop it.".into());
        }
        let id = self.shared.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        if inner.snapshot.job.id > 0 {
            let last = inner.snapshot.job.clone();
            inner.ended.push_back(last);
            if inner.ended.len() > 32 {
                inner.ended.pop_front();
            }
        }
        inner.snapshot.job = Job {
            id,
            kind: request.kind().into(),
            state: "running".into(),
            message: String::new(),
        };
        drop(inner);
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.requests
            .send((id, request))
            .map_err(|_| "The connection has closed.".to_string())?;
        Ok(id)
    }
    /// How a request stands or ended, though others may have been made since.
    pub fn job(&self, id: u64) -> Option<Job> {
        let inner = self.shared.inner.lock().unwrap();
        std::iter::once(&inner.snapshot.job)
            .chain(inner.ended.iter().rev())
            .find(|job| job.id == id && id > 0)
            .cloned()
    }
    /// A query's results, once its job has ended.
    pub fn result(&self, job: u64) -> Option<Arc<QueryResult>> {
        let inner = self.shared.inner.lock().unwrap();
        inner.results.iter().find(|r| r.job_id == job).cloned()
    }
    pub fn children(&self, job: u64) -> Option<Arc<Vec<Node>>> {
        let inner = self.shared.inner.lock().unwrap();
        inner
            .children
            .iter()
            .find(|(id, _)| *id == job)
            .map(|(_, nodes)| nodes.clone())
    }
    /// An object read by a job, once it has ended.
    pub fn object(&self, job: u64) -> Option<Arc<objects::Definition>> {
        let inner = self.shared.inner.lock().unwrap();
        inner
            .objects
            .iter()
            .find(|(id, _)| *id == job)
            .map(|(_, d)| d.clone())
    }
    /// The changes made from this tab, newest last.
    pub fn changes(&self) -> Vec<objects::Change> {
        self.shared.inner.lock().unwrap().changes.clone()
    }
    /// What a change will run, planned without the server, for a person to see first.
    pub fn plan(&self, request: &Request) -> Result<objects::Plan> {
        request.validate()?;
        let engine = self.snapshot().engine;
        match request {
            Request::SaveCode {
                path, kind, text, ..
            } => objects::plan_code(&engine, kind, &objects::place(&engine, path)?, text),
            Request::AlterTable {
                path,
                before,
                after,
            } => objects::plan_table(&engine, &objects::place(&engine, path)?, before, after),
            Request::EditRows {
                path,
                design,
                edits,
            } => Ok(objects::Plan {
                statements: rows::plan_rows(
                    &engine,
                    &objects::place(&engine, path)?,
                    design,
                    edits,
                )?,
                warnings: Vec::new(),
                summary: format!(
                    "{} {} in the open transaction: commit to keep them, or roll back.",
                    edits.len(),
                    if edits.len() == 1 {
                        "row changes"
                    } else {
                        "rows change"
                    }
                ),
            }),
            Request::Undo { change } => {
                let found = self
                    .changes()
                    .into_iter()
                    .find(|c| c.id == *change)
                    .ok_or("That change is no longer kept.")?;
                undo_plan(&engine, &found)
            }
            _ => Err("Only a change is planned.".into()),
        }
    }
    /// Stops the running request; the connection stays.
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        self.shared.stop_asked.notify_waiters();
        let canceller = self.shared.inner.lock().unwrap().canceller.take();
        let Some(canceller) = canceller else {
            return;
        };
        match canceller {
            Canceller::Sqlite(handle) => handle.interrupt(),
            Canceller::Signal => {}
            Canceller::Oracle(conn) => {
                // The break is a call to the server: made away from the window.
                let _ = std::thread::Builder::new()
                    .name("linxterm-database-cancel".into())
                    .spawn(move || {
                        let _ = conn.break_execution();
                    });
            }
            other => {
                // A network cancel needs a connection of its own, made away from the window.
                let _ = std::thread::Builder::new()
                    .name("linxterm-database-cancel".into())
                    .spawn(move || {
                        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        {
                            runtime.block_on(async move {
                                let _ = tokio::time::timeout(Duration::from_secs(10), async {
                                    match other {
                                        Canceller::Postgres(token) => {
                                            postgres::cancel(token).await;
                                        }
                                        Canceller::MySql(opts, id) => {
                                            mysql::cancel(*opts, id).await
                                        }
                                        Canceller::Sqlite(_)
                                        | Canceller::Oracle(_)
                                        | Canceller::Signal => {}
                                    }
                                })
                                .await;
                            });
                        }
                    });
            }
        }
    }
    pub fn disconnect(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_waiters();
        self.cancel();
    }
}

impl Drop for DbConnection {
    fn drop(&mut self) {
        self.disconnect();
        // The thread ends by itself; a slow server must not hold the window.
        drop(self.worker.take());
    }
}

async fn open(
    shared: &Shared,
    target: &Target,
    password: Option<Zeroizing<String>>,
) -> Result<(Live, Option<Zeroizing<String>>)> {
    if target.engine == "sqlite" {
        return sqlite::open(shared, target).map(|l| (Live::Sqlite(l), None));
    }
    if target.engine == "oracle" {
        // Oracle's client library is asked for, and downloaded, before the password.
        oracledb::ensure_client(shared).await?;
    }
    let key = password_key(&target.engine, &target.host, target.port, &target.user);
    let mut from_vault = false;
    let mut password = match password {
        Some(given) => Some(given),
        None if target.remember => {
            let saved = crate::credentials::saved_secret(&key).ok().flatten();
            from_vault = saved.is_some();
            saved
        }
        None => None,
    };
    let mut typed = false;
    loop {
        let attempt = async {
            match target.engine.as_str() {
                "postgresql" => {
                    postgres::open(shared, target, password.as_deref().map(String::as_str))
                        .await
                        .map(Live::Postgres)
                }
                "sqlserver" => {
                    sqlserver::open(shared, target, password.as_deref().map(String::as_str))
                        .await
                        .map(|l| Live::SqlServer(Box::new(l)))
                }
                "oracle" => oracledb::open(shared, target, password.as_deref().map(String::as_str))
                    .map(|l| Live::Oracle(Box::new(l))),
                _ => mysql::open(shared, target, password.as_deref().map(String::as_str))
                    .await
                    .map(Live::MySql),
            }
        };
        let outcome = tokio::select! {
            _ = shared.stopped() => return Err("Disconnected.".into()),
            outcome = tokio::time::timeout(CONNECT_WAIT, attempt) => outcome
                .map_err(|_| format!("{}:{} did not answer in time.", target.host, target.port))?,
        };
        match outcome {
            Ok(live) => {
                if typed && target.remember {
                    if let Some(typed) = &password {
                        if let Err(error) = crate::credentials::save_secret(&key, typed) {
                            shared.update(|s| {
                                s.message =
                                    format!("The password could not be kept in the vault: {error}")
                            });
                        }
                    }
                }
                return Ok((live, password));
            }
            // A kept password the server no longer takes is asked for again.
            Err(Opened::Failed(_)) if from_vault => {
                from_vault = false;
                password = None;
            }
            Err(Opened::NeedsPassword) if password.is_none() => {
                typed = true;
                password = Some(
                    shared
                        .ask(
                            "password",
                            &format!("Password for {} on {}", target.user, target.host),
                        )
                        .await?,
                );
            }
            Err(Opened::NeedsPassword) => {
                return Err("The server refused the account or password.".into())
            }
            Err(Opened::Failed(error)) => return Err(error),
        }
    }
}

/// Why signing in did not give a connection.
pub(crate) enum Opened {
    NeedsPassword,
    Failed(String),
}

async fn run(
    shared: &Shared,
    mut target: Target,
    password: Option<Zeroizing<String>>,
    tunnel: Option<(Session, Option<std::path::PathBuf>)>,
    mut receiver: mpsc::UnboundedReceiver<(u64, Request)>,
) -> Result<()> {
    // Kept for as long as the connection: dropping it closes the tunnel.
    let _tunnel = match tunnel {
        Some((ssh, known_hosts)) => {
            let made = tunnel::open(shared, ssh, known_hosts, &target.host, target.port).await?;
            target.via = Some(made.port);
            Some(made)
        }
        None => None,
    };
    // The password signed in with stays in memory while connected, to use another database.
    let (mut live, password) = open(shared, &target, password).await?;
    let server = match &mut live {
        Live::Postgres(l) => l.server.clone(),
        Live::MySql(l) => l.server.clone(),
        Live::SqlServer(l) => l.server.clone(),
        Live::Oracle(l) => l.server.clone(),
        Live::Sqlite(l) => l.server.clone(),
    };
    shared.update(|s| {
        s.phase = "ready".into();
        s.server = server;
        s.database = live.database();
        s.message = "Connected.".into();
    });
    loop {
        let next = tokio::select! {
            _ = shared.stopped() => None,
            next = receiver.recv() => next,
        };
        let Some((id, request)) = next else {
            return Ok(());
        };
        let started = Instant::now();
        let outcome: Result<String> = match request {
            Request::Children { path } => live.children(&path).await.map(|mut nodes| {
                let total = nodes.len();
                nodes.truncate(crate::listing::most());
                let count = nodes.len();
                let mut inner = shared.inner.lock().unwrap();
                if inner.children.len() >= 8 {
                    inner.children.remove(0);
                }
                inner.children.push((id, Arc::new(nodes)));
                if count < total {
                    crate::listing::shown_of(count, total)
                } else {
                    format!("{count} items.")
                }
            }),
            Request::Query {
                sql,
                max_rows,
                begin,
                reading,
            } => {
                let mut out = Collector::new(id, max_rows.unwrap_or(DEFAULT_ROWS));
                let open = shared.inner.lock().unwrap().snapshot.in_transaction;
                if begin && !open {
                    let statement = live.begin_statement();
                    if let Err(error) = live.execute(statement).await {
                        out.message(format!("The transaction could not be started: {error}"));
                    } else {
                        shared.update(|s| s.in_transaction = true);
                    }
                }
                let ran = if reading {
                    live.query_reading(&target.engine, shared, &sql, &mut out)
                        .await
                } else {
                    live.query(shared, &sql, &mut out).await
                };
                shared.set_canceller(None);
                out.result.elapsed_ms = started.elapsed().as_millis() as u64;
                let summary = summary(&out.result);
                // What arrived before an error or a stop is kept, so it can be seen.
                let mut inner = shared.inner.lock().unwrap();
                if inner.results.len() >= 4 {
                    inner.results.remove(0);
                }
                inner.results.push(Arc::new(out.result));
                drop(inner);
                ran.map(|()| summary)
            }
            Request::Transaction { commit } => {
                let statement = if commit { "COMMIT" } else { "ROLLBACK" };
                let ended = live.execute(statement).await;
                if ended.is_ok() {
                    shared.update(|s| s.in_transaction = false);
                }
                ended.map(|()| {
                    if commit {
                        "Committed: the changes are kept.".to_string()
                    } else {
                        "Rolled back: the changes are undone.".to_string()
                    }
                })
            }
            Request::Object { path, kind } => live
                .definition(&target.engine, &path, &kind)
                .await
                .map(|definition| {
                    let said = format!("Read {}.", definition.name);
                    let mut inner = shared.inner.lock().unwrap();
                    if inner.objects.len() >= 8 {
                        inner.objects.remove(0);
                    }
                    inner.objects.push((id, Arc::new(definition)));
                    said
                }),
            Request::SaveCode {
                path,
                kind,
                text,
                expected,
            } => {
                save_code(
                    shared,
                    &mut live,
                    &target.engine,
                    path,
                    kind,
                    &text,
                    &expected,
                    None,
                )
                .await
            }
            Request::AlterTable {
                path,
                before,
                after,
            } => {
                alter_table(
                    shared,
                    &mut live,
                    &target.engine,
                    path,
                    &before,
                    &after,
                    None,
                )
                .await
            }
            Request::Undo { change } => undo(shared, &mut live, &target.engine, change).await,
            Request::EditRows {
                path,
                design,
                edits,
            } => edit_rows(shared, &mut live, &target.engine, &path, &design, &edits).await,
            Request::UseDatabase { name } => match &mut live {
                Live::Postgres(_) => {
                    let mut next = target.clone();
                    next.database = name.clone();
                    // A PostgreSQL connection stays in its database, so another is made.
                    match postgres::open(shared, &next, password.as_deref().map(String::as_str)).await {
                        Ok(other) => {
                            live = Live::Postgres(other);
                            Ok(format!("Using {name}."))
                        }
                        Err(Opened::NeedsPassword) => Err(
                            "Disconnect and connect again to use that database: it needs the password again.".into(),
                        ),
                        Err(Opened::Failed(error)) => Err(error),
                    }
                }
                Live::SqlServer(l) => l
                    .use_database(&name)
                    .await
                    .map(|()| format!("Using {name}.")),
                Live::MySql(l) => l
                    .use_database(&name)
                    .await
                    .map(|()| format!("Using {name}.")),
                Live::Oracle(l) => l.use_database(&name).map(|()| format!("Using {name}.")),
                Live::Sqlite(_) => Err("A SQLite file is one database.".into()),
            },
        };
        let database = live.database();
        if let Some(open) = live.in_transaction() {
            shared.update(|s| s.in_transaction = open);
        }
        let cancelled = shared.cancelled();
        shared.update(|s| {
            s.database = database;
            // A stopped query some engines end quietly (MySQL's SLEEP) still counts as stopped.
            let stopped_query = cancelled && s.job.kind == "query";
            s.job.state = match (&outcome, cancelled) {
                (Ok(_), _) if stopped_query => "cancelled",
                (Ok(_), _) => "complete",
                (Err(_), true) => "cancelled",
                (Err(_), false) => "error",
            }
            .into();
            s.job.message = match outcome {
                Ok(_) if stopped_query => "Stopped. What arrived before it stopped is kept.".into(),
                Ok(text) => text,
                Err(_) if cancelled => "Stopped. What arrived before it stopped is kept.".into(),
                Err(error) => error,
            };
        });
    }
}

/// Runs the grid's edits after a savepoint in the tab's transaction, which starts if none is open.
/// Each statement must change exactly one row; otherwise the edit goes back to the savepoint and
/// says which row, and what the transaction held before stays.
async fn edit_rows(
    shared: &Shared,
    live: &mut Live,
    engine: &str,
    path: &[String],
    design: &objects::TableDesign,
    edits: &[rows::RowEdit],
) -> Result<String> {
    if shared.inner.lock().unwrap().snapshot.read_only {
        return Err("This session is read-only: its rows are not changed.".into());
    }
    let statements = rows::plan_rows(engine, &objects::place(engine, path)?, design, edits)?;
    let open = shared.inner.lock().unwrap().snapshot.in_transaction;
    if !open {
        live.execute(live.begin_statement())
            .await
            .map_err(|e| format!("The transaction could not be started: {e}"))?;
        shared.update(|s| s.in_transaction = true);
    }
    let (save, back) = rows::savepoint(engine);
    live.execute(save).await?;
    for (index, statement) in statements.iter().enumerate() {
        let mut out = Collector::new(0, 1);
        let ran = live.query(shared, statement, &mut out).await;
        let changed = out
            .result
            .sets
            .iter()
            .filter_map(|s| s.affected)
            .sum::<u64>();
        let problem = match ran {
            Err(error) => Some(error),
            Ok(()) if changed != 1 => Some(format!(
                "Row {} changed {changed} rows, not one: it changed or went since it was read.",
                index + 1
            )),
            Ok(()) => None,
        };
        if let Some(problem) = problem {
            let _ = live.execute(back).await;
            return Err(format!(
                "Nothing of this edit was kept. {problem} Read the table again and edit it there."
            ));
        }
    }
    Ok(format!(
        "{} {} in the open transaction: commit to keep {}, or roll back.",
        statements.len(),
        if statements.len() == 1 {
            "row changed"
        } else {
            "rows changed"
        },
        if statements.len() == 1 { "it" } else { "them" }
    ))
}

/// A change is refused on a read-only session, or while a transaction is open on the tab.
fn ready_to_change(shared: &Shared) -> Result<()> {
    let snapshot = shared.inner.lock().unwrap().snapshot.clone();
    if snapshot.read_only {
        return Err("This session is read-only: its objects are not changed.".into());
    }
    if snapshot.in_transaction {
        return Err("A transaction is open in this tab: commit or roll it back first.".into());
    }
    Ok(())
}

fn record(shared: &Shared, mut change: objects::Change) -> u64 {
    let mut inner = shared.inner.lock().unwrap();
    inner.next_change += 1;
    change.id = inner.next_change;
    change.at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Some(undone) = change.undo_of {
        if let Some(earlier) = inner.changes.iter_mut().find(|c| c.id == undone) {
            earlier.undone = true;
        }
    }
    if inner.changes.len() >= 50 {
        inner.changes.remove(0);
    }
    let id = change.id;
    inner.changes.push(change);
    id
}

fn changed_since(name: &str) -> String {
    format!("{name} was changed on the server after it was opened here, so nothing was run. Open it again to see it as it is now.")
}

/// What Undo will run for a change: its old definition saved again, or the way back for a table.
fn undo_plan(engine: &str, change: &objects::Change) -> Result<objects::Plan> {
    if change.undone {
        return Err("That change has been undone already.".into());
    }
    let place = objects::place(engine, &change.path)?;
    if change.kind == "table" {
        let now = change
            .after_table
            .as_ref()
            .ok_or("The table could not be read after the change, so it cannot be undone here.")?;
        let target = objects::undo_target(change).ok_or("That change cannot be undone here.")?;
        objects::plan_table(engine, &place, now, &target)
    } else {
        objects::plan_code(engine, &change.kind, &place, &change.before_text)
    }
}

#[allow(clippy::too_many_arguments)]
async fn save_code(
    shared: &Shared,
    live: &mut Live,
    engine: &str,
    path: Vec<String>,
    kind: String,
    text: &str,
    expected: &str,
    undo_of: Option<u64>,
) -> Result<String> {
    let place = objects::place(engine, &path)?;
    let plan = objects::plan_code(engine, &kind, &place, text)?;
    ready_to_change(shared)?;
    let current = live.definition(engine, &path, &kind).await?;
    if !current.editable {
        return Err(current.note);
    }
    if !objects::same_text(&current.text, expected) {
        return Err(changed_since(&place.name));
    }
    if let Err(error) = live.apply(&place, &plan.statements, true).await {
        // MariaDB and MySQL drop the old one first: if the new one was refused, the old one is put
        // back at once.
        if engine == "mysql" && live.definition(engine, &path, &kind).await.is_err() {
            let restored = match objects::plan_code(engine, &kind, &place, &current.text) {
                Ok(old) => live.apply(&place, &old.statements, true).await,
                Err(problem) => Err(problem),
            };
            return Err(match restored {
                Ok(()) => format!("{error}\nThe server refused the new one, so the old one was put back as it was."),
                Err(problem) => format!("{error}\nThe old one could not be put back ({problem}). Its definition before the change follows, to make it again as a query:\n{}", current.text),
            });
        }
        return Err(error);
    }
    // Oracle keeps a definition with errors in it: the old one is put back at once.
    let errors = live.errors(&place, &kind);
    if !errors.is_empty() {
        let restored = match objects::plan_code(engine, &kind, &place, &current.text) {
            Ok(old) => live.apply(&place, &old.statements, true).await,
            Err(error) => Err(error),
        };
        let shown = errors
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(match restored {
            Ok(()) => format!("Oracle found errors in it, so the old definition was put back:\n{shown}"),
            Err(error) => format!("Oracle found errors in it, and the old definition could not be put back ({error}). Open it again to see it as it is now:\n{shown}"),
        });
    }
    let after = live
        .definition(engine, &path, &kind)
        .await
        .map(|d| d.text)
        .unwrap_or_default();
    record(
        shared,
        objects::Change {
            kind,
            path,
            name: place.name.clone(),
            statements: plan.statements,
            undo_of,
            before_text: current.text,
            after_text: after,
            ..Default::default()
        },
    );
    Ok(if undo_of.is_some() {
        format!("Undone: {} is as it was before.", place.name)
    } else {
        format!("Saved {}.", place.name)
    })
}

#[allow(clippy::too_many_arguments)]
async fn alter_table(
    shared: &Shared,
    live: &mut Live,
    engine: &str,
    path: Vec<String>,
    before: &objects::TableDesign,
    after: &objects::TableDesign,
    undo_of: Option<u64>,
) -> Result<String> {
    let place = objects::place(engine, &path)?;
    // Planned first from what the designer was given, so a mistake is said before the server is asked.
    objects::plan_table(engine, &place, before, after)?;
    ready_to_change(shared)?;
    let current = live
        .definition(engine, &path, "table")
        .await?
        .table
        .ok_or("The table's columns could not be read.")?;
    if !current.same_as(before) {
        return Err(changed_since(&place.name));
    }
    // Planned again from the table as the server has it, with its own constraints' names.
    let plan = objects::plan_table(engine, &place, &current, after)?;
    if let Err(error) = live.apply(&place, &plan.statements, false).await {
        // Oracle keeps each statement as it runs: what did run is kept as a change, to undo.
        if engine == "oracle" {
            if let Some(now) = live
                .definition(engine, &path, "table")
                .await
                .ok()
                .and_then(|d| d.table)
                .filter(|now| !now.same_as(&current))
            {
                record(
                    shared,
                    objects::Change {
                        kind: "table".into(),
                        path,
                        name: place.name.clone(),
                        statements: plan.statements,
                        undo_of,
                        before_table: Some(current),
                        after_table: Some(now),
                        renames: objects::renames_of(engine, after),
                        ..Default::default()
                    },
                );
                return Err(format!(
                    "{error}\nUndo the last change puts the table back as it was."
                ));
            }
        }
        return Err(error);
    }
    let now = live
        .definition(engine, &path, "table")
        .await
        .ok()
        .and_then(|d| d.table);
    record(
        shared,
        objects::Change {
            kind: "table".into(),
            path,
            name: place.name.clone(),
            statements: plan.statements,
            undo_of,
            before_table: Some(current),
            after_table: now,
            renames: objects::renames_of(engine, after),
            ..Default::default()
        },
    );
    Ok(if undo_of.is_some() {
        format!("Undone: {} is as it was before.", place.name)
    } else {
        format!("Changed {}.", place.name)
    })
}

async fn undo(shared: &Shared, live: &mut Live, engine: &str, id: u64) -> Result<String> {
    let change = shared
        .inner
        .lock()
        .unwrap()
        .changes
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or("That change is no longer kept.")?;
    undo_plan(engine, &change)?;
    if change.kind == "table" {
        let now = change.after_table.clone().unwrap_or_default();
        let target = objects::undo_target(&change).ok_or("That change cannot be undone here.")?;
        alter_table(
            shared,
            live,
            engine,
            change.path.clone(),
            &now,
            &target,
            Some(id),
        )
        .await
    } else {
        save_code(
            shared,
            live,
            engine,
            change.path.clone(),
            change.kind.clone(),
            &change.before_text,
            &change.after_text,
            Some(id),
        )
        .await
    }
}

fn summary(result: &QueryResult) -> String {
    let rows: usize = result.sets.iter().map(|s| s.rows.len()).sum();
    let changed: u64 = result.sets.iter().filter_map(|s| s.affected).sum();
    let cut = result.sets.iter().any(|s| s.truncated);
    let mut parts = vec![format!(
        "{} {}",
        rows,
        if rows == 1 { "row" } else { "rows" }
    )];
    if changed > 0 {
        parts.push(format!("{changed} changed"));
    }
    if cut {
        parts.push("more were not kept".into());
    }
    format!("{} in {} ms.", parts.join(", "), result.elapsed_ms)
}
