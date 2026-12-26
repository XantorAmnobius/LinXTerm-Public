//! Oracle, through Oracle's own client library (see `oracle_client`), which LinXTerm downloads only
//! when a person first connects to Oracle and says yes. The library's calls block; this connection
//! has a thread of its own, so they run on it, and Stop asks the server to break the running call
//! from another thread. A script is split into statements as SQL*Plus does: at semicolons, and at
//! a line holding only "/" after a PL/SQL block.
use super::objects::{Definition, Place, TableColumn, TableDesign, TableIndex};
use super::{Collector, Column, Node, Opened, Result, Shared, Target};
use ::oracle::sql_type::OracleType;
use ::oracle::{Connection, Connector, SqlValue};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub(crate) struct Live {
    conn: Arc<Connection>,
    pub server: String,
    pub database: String,
    read_only: bool,
    /// A person is committing by hand: changes wait for Commit or Rollback.
    by_hand: bool,
}

/// Makes sure Oracle's client library is here and loaded: asks the person first, and downloads it
/// on their yes.
pub(crate) async fn ensure_client(shared: &Shared) -> Result<()> {
    // On Linux, Oracle's library needs the system's libaio; nothing is downloaded without it.
    #[cfg(target_os = "linux")]
    if super::oracle_client::system_libaio().is_none() {
        return Err("Oracle's client library needs the system's libaio package, which is not installed. Install libaio1t64 (libaio1 on older systems), for example with: sudo apt install libaio1t64. Then connect again.".into());
    }
    let libraries = match super::oracle_client::installed() {
        Some(libraries) => libraries,
        None => {
            let question = super::oracle_client::question()?;
            let answer = shared.ask("driver", &question).await?;
            if answer.as_str() != "download" {
                return Err(
                    "Oracle sessions need Oracle Instant Client; it was not downloaded.".into(),
                );
            }
            shared.update(|s| s.message = "Downloading Oracle Instant Client…".into());
            let installed = super::oracle_client::install(&mut |got, all| {
                if shared.stop.load(Ordering::SeqCst) {
                    return Err("Disconnected.".into());
                }
                shared.update(|s| {
                    s.message = format!(
                        "Downloading Oracle Instant Client: {} of {} MB…",
                        got / 1_000_000,
                        all.div_ceil(1_000_000)
                    )
                });
                Ok(())
            })?;
            shared.update(|s| s.message = "Oracle Instant Client is ready.".into());
            installed
        }
    };
    super::oracle_client::load(&libraries)
}

fn connect_string(target: &Target) -> String {
    let (host, port) = match target.via {
        Some(port) => ("127.0.0.1".to_string(), port),
        None if target.host.contains(':') && !target.host.starts_with('[') => {
            (format!("[{}]", target.host), target.port)
        }
        None => (target.host.clone(), target.port),
    };
    let wait = "connect_timeout=20&transport_connect_timeout=10";
    if target.tls == "verify" {
        format!(
            "tcps://{host}:{port}/{}?{wait}&ssl_server_dn_match=true&wallet_location=system",
            target.database
        )
    } else {
        format!("tcp://{host}:{port}/{}?{wait}", target.database)
    }
}

pub(crate) fn open(
    shared: &Shared,
    target: &Target,
    password: Option<&str>,
) -> std::result::Result<Live, Opened> {
    let Some(password) = password else {
        return Err(Opened::NeedsPassword);
    };
    let conn = Connector::new(target.user.as_str(), password, connect_string(target))
        .connect()
        .map_err(|e| {
            let text = e.to_string();
            if text.contains("ORA-01017") {
                Opened::Failed(format!(
                    "The server refused the account or password: {text}"
                ))
            } else {
                Opened::Failed(format!("The server refused the connection: {text}"))
            }
        })?;
    let conn = Arc::new(conn);
    let mut live = Live {
        conn,
        server: "Oracle".into(),
        database: target.user.to_uppercase(),
        read_only: target.read_only,
        by_hand: false,
    };
    if let Ok((_, banner)) = live.conn.server_version() {
        live.server = banner.lines().next().unwrap_or("Oracle").trim().to_string();
    }
    if let Some(schema) = live.one("SELECT sys_context('USERENV', 'CURRENT_SCHEMA') FROM dual") {
        live.database = schema;
    }
    // What a script prints with DBMS_OUTPUT is shown with its results.
    let _ = live
        .conn
        .execute("BEGIN DBMS_OUTPUT.ENABLE(NULL); END;", &[]);
    let protocol = live
        .one("SELECT sys_context('USERENV', 'NETWORK_PROTOCOL') FROM dual")
        .unwrap_or_default();
    shared.update(|s| {
        s.security = if protocol.eq_ignore_ascii_case("tcps") {
            "Encrypted with TLS; the certificate was checked.".into()
        } else {
            "Not encrypted with TLS. Oracle's own network encryption is used if the server asks for it.".into()
        };
    });
    Ok(live)
}

/// A value as text. Binary values are shown in hexadecimal, as Oracle's tools show them.
fn text(value: &SqlValue) -> Option<String> {
    if value.is_null().unwrap_or(false) {
        return None;
    }
    let binary = matches!(
        value.oracle_type(),
        Ok(OracleType::BLOB | OracleType::Raw(_) | OracleType::LongRaw)
    );
    if binary {
        return Some(match value.get::<Vec<u8>>() {
            Ok(bytes) => {
                let shown: String = bytes
                    .iter()
                    .take(4096)
                    .map(|b| format!("{b:02X}"))
                    .collect();
                format!("{shown}{}", if bytes.len() > 4096 { "…" } else { "" })
            }
            Err(error) => format!("({error})"),
        });
    }
    Some(
        value
            .get::<String>()
            .unwrap_or_else(|error| format!("({error})")),
    )
}

fn node(kind: &str, name: String, path: &[String], has_children: bool, detail: String) -> Node {
    let mut at = path.to_vec();
    at.push(name.clone());
    Node {
        kind: kind.into(),
        name,
        path: at,
        has_children,
        detail,
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Whether a statement is a PL/SQL block, which keeps its semicolons and ends at "/" or the end.
fn is_block(words: &[String]) -> bool {
    let mut w = words.iter().map(String::as_str);
    match w.next() {
        Some("BEGIN" | "DECLARE") => true,
        Some("CREATE") => {
            let mut next = w.next();
            if next == Some("OR") {
                w.next();
                next = w.next();
            }
            if matches!(next, Some("EDITIONABLE" | "NONEDITIONABLE")) {
                next = w.next();
            }
            matches!(
                next,
                Some("PROCEDURE" | "FUNCTION" | "PACKAGE" | "TRIGGER" | "TYPE" | "LIBRARY")
            )
        }
        _ => false,
    }
}

/// A script's statements, without the semicolons that end them (a PL/SQL block keeps its own).
pub(crate) fn statements(sql: &str) -> Vec<String> {
    let chars: Vec<char> = sql.chars().collect();
    let mut all = Vec::new();
    let mut current = String::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut at_line_start = true;
    let mut i = 0;
    let end_word = |word: &mut String, words: &mut Vec<String>| {
        if !word.is_empty() && words.len() < 6 {
            words.push(word.to_uppercase());
        }
        word.clear();
    };
    let flush = |current: &mut String, words: &mut Vec<String>, all: &mut Vec<String>| {
        let text = current.trim();
        if !text.is_empty() {
            all.push(text.to_string());
        }
        current.clear();
        words.clear();
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // A line holding only "/" ends the statement before it.
        if at_line_start {
            let mut j = i;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                j += 1;
            }
            if chars.get(j) == Some(&'/') {
                let mut k = j + 1;
                while k < chars.len() && (chars[k] == ' ' || chars[k] == '\t' || chars[k] == '\r') {
                    k += 1;
                }
                if k == chars.len() || chars[k] == '\n' {
                    end_word(&mut word, &mut words);
                    flush(&mut current, &mut words, &mut all);
                    i = k + 1;
                    continue;
                }
            }
        }
        at_line_start = c == '\n';
        match c {
            '-' if next == Some('-') => {
                end_word(&mut word, &mut words);
                while i < chars.len() && chars[i] != '\n' {
                    current.push(chars[i]);
                    i += 1;
                }
                continue;
            }
            '/' if next == Some('*') => {
                end_word(&mut word, &mut words);
                current.push_str("/*");
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    current.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    current.push_str("*/");
                    i += 2;
                }
                continue;
            }
            '\'' | '"' => {
                // q'[...]' and the like quote with the character after q'.
                let alternative = c == '\''
                    && (word.eq_ignore_ascii_case("q") || word.eq_ignore_ascii_case("nq"));
                end_word(&mut word, &mut words);
                current.push(c);
                i += 1;
                if alternative && i < chars.len() {
                    let open = chars[i];
                    let close = match open {
                        '[' => ']',
                        '{' => '}',
                        '<' => '>',
                        '(' => ')',
                        other => other,
                    };
                    current.push(open);
                    i += 1;
                    while i < chars.len() && !(chars[i] == close && chars.get(i + 1) == Some(&'\''))
                    {
                        current.push(chars[i]);
                        i += 1;
                    }
                    if i < chars.len() {
                        current.push(close);
                        current.push('\'');
                        i += 2;
                    }
                    continue;
                }
                while i < chars.len() {
                    current.push(chars[i]);
                    if chars[i] == c {
                        if chars.get(i + 1) == Some(&c) {
                            current.push(c);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            ';' if !is_block(&words) => {
                end_word(&mut word, &mut words);
                flush(&mut current, &mut words, &mut all);
                i += 1;
                continue;
            }
            _ => {
                if c.is_alphanumeric() || c == '_' || c == '$' || c == '#' {
                    word.push(c);
                } else {
                    end_word(&mut word, &mut words);
                }
                current.push(c);
            }
        }
        i += 1;
    }
    end_word(&mut word, &mut words);
    flush(&mut current, &mut words, &mut all);
    all
}

impl Live {
    fn one(&self, sql: &str) -> Option<String> {
        self.conn
            .query_row(sql, &[])
            .ok()
            .and_then(|row| row.sql_values().first().and_then(text))
    }
    fn names(&self, sql: &str, params: &[&dyn ::oracle::sql_type::ToSql]) -> Result<Vec<String>> {
        let rows = self.conn.query(sql, params).map_err(|e| e.to_string())?;
        let mut names = Vec::new();
        for row in rows {
            let row = row.map_err(|e| e.to_string())?;
            if let Some(name) = row.sql_values().first().and_then(text) {
                names.push(name);
            }
        }
        Ok(names)
    }
    pub fn canceller(&self) -> super::Canceller {
        super::Canceller::Oracle(self.conn.clone())
    }
    pub fn children(&self, path: &[String]) -> Result<Vec<Node>> {
        Ok(match path {
            // The schemas people made, the account's own first; Oracle's own are left out.
            [] => self
                .names(
                    "SELECT username FROM all_users WHERE oracle_maintained = 'N' OR username = USER ORDER BY CASE WHEN username = USER THEN 0 ELSE 1 END, username",
                    &[],
                )?
                .into_iter()
                .map(|name| node("schema", name, path, true, String::new()))
                .collect(),
            [_] => ["Tables", "Views", "Procedures", "Functions", "Packages", "Triggers", "Sequences"]
                .iter()
                .map(|f| node("folder", f.to_string(), path, true, f.to_lowercase()))
                .collect(),
            [schema, group] => {
                let (object_type, kind, inside) = match group.as_str() {
                    "Tables" => ("TABLE", "table", true),
                    "Views" => ("VIEW", "view", true),
                    "Procedures" => ("PROCEDURE", "procedure", false),
                    "Functions" => ("FUNCTION", "function", false),
                    "Packages" => ("PACKAGE", "package", false),
                    "Triggers" => ("TRIGGER", "trigger", false),
                    "Sequences" => ("SEQUENCE", "sequence", false),
                    _ => return Ok(Vec::new()),
                };
                self.names(
                    "SELECT object_name FROM all_objects WHERE owner = :1 AND object_type = :2 AND object_name NOT LIKE 'BIN$%' ORDER BY object_name",
                    &[schema, &object_type],
                )?
                .into_iter()
                .map(|name| node(kind, name, path, inside, String::new()))
                .collect()
            }
            [schema, _, table] => {
                let rows = self
                    .conn
                    .query(
                        "SELECT column_name, data_type || CASE WHEN data_type IN ('VARCHAR2', 'CHAR', 'RAW') THEN '(' || data_length || ')' WHEN data_type IN ('NVARCHAR2', 'NCHAR') THEN '(' || char_length || ')' WHEN data_type = 'NUMBER' AND data_precision IS NOT NULL THEN '(' || data_precision || ',' || data_scale || ')' ELSE '' END || CASE WHEN nullable = 'N' THEN ' not null' ELSE '' END FROM all_tab_columns WHERE owner = :1 AND table_name = :2 ORDER BY column_id",
                        &[schema, table],
                    )
                    .map_err(|e| e.to_string())?;
                let mut nodes = Vec::new();
                for row in rows {
                    let row = row.map_err(|e| e.to_string())?;
                    let cells = row.sql_values();
                    let name = cells.first().and_then(text).unwrap_or_default();
                    let detail = cells.get(1).and_then(text).unwrap_or_default();
                    nodes.push(node("column", name, path, false, detail));
                }
                nodes
            }
            _ => Vec::new(),
        })
    }
    /// Each row's cells as text.
    fn rows(
        &self,
        sql: &str,
        params: &[&dyn ::oracle::sql_type::ToSql],
    ) -> Result<Vec<Vec<Option<String>>>> {
        let rows = self.conn.query(sql, params).map_err(|e| e.to_string())?;
        let mut all = Vec::new();
        for row in rows {
            let row = row.map_err(|e| e.to_string())?;
            all.push(row.sql_values().iter().map(text).collect());
        }
        Ok(all)
    }
    /// What DBMS_METADATA writes for an object, without storage clauses.
    fn ddl(&self, object_type: &str, place: &Place) -> Result<String> {
        let _ = self.conn.execute("BEGIN DBMS_METADATA.SET_TRANSFORM_PARAM(DBMS_METADATA.SESSION_TRANSFORM, 'SEGMENT_ATTRIBUTES', FALSE); DBMS_METADATA.SET_TRANSFORM_PARAM(DBMS_METADATA.SESSION_TRANSFORM, 'STORAGE', FALSE); END;", &[]);
        let row = self
            .conn
            .query_row(
                "SELECT DBMS_METADATA.GET_DDL(:1, :2, :3) FROM dual",
                &[&object_type, &place.name, &place.schema],
            )
            .map_err(|e| e.to_string())?;
        Ok(row
            .sql_values()
            .first()
            .and_then(text)
            .unwrap_or_default()
            .trim()
            .to_string())
    }
    /// An object's definition, or a table's design and the statement that makes it.
    pub fn definition(&self, place: &Place, path: &[String], kind: &str) -> Result<Definition> {
        let mut definition = Definition {
            kind: kind.into(),
            path: path.to_vec(),
            database: String::new(),
            schema: place.schema.clone(),
            name: place.name.clone(),
            ..Default::default()
        };
        let gone = || {
            format!(
                "{} is not there, or this account may not see it: read the tree again.",
                place.name
            )
        };
        match kind {
            "procedure" | "function" | "trigger" | "package" => {
                let types: &[&str] = match kind {
                    "package" => &["PACKAGE", "PACKAGE BODY"],
                    "procedure" => &["PROCEDURE"],
                    "function" => &["FUNCTION"],
                    _ => &["TRIGGER"],
                };
                let mut parts = Vec::new();
                for object_type in types {
                    let lines = self.names(
                        "SELECT text FROM all_source WHERE owner = :1 AND name = :2 AND type = :3 ORDER BY line",
                        &[&place.schema, &place.name, object_type],
                    )?;
                    if !lines.is_empty() {
                        parts.push(format!("CREATE OR REPLACE {}", lines.concat().trim_end()));
                    }
                }
                if parts.is_empty() {
                    return Err(gone());
                }
                definition.text = parts.join("\n/\n");
                let wrapped = parts.iter().any(|p| {
                    p.lines()
                        .next()
                        .is_some_and(|l| l.to_lowercase().contains(" wrapped"))
                });
                definition.editable = !wrapped;
                definition.note = if wrapped {
                    "Oracle keeps this object wrapped: its source cannot be read or changed here."
                        .into()
                } else {
                    "Saving runs it as CREATE OR REPLACE. Oracle has no transaction for this: if it finds errors, LinXTerm puts the old definition back straight away.".into()
                };
            }
            "view" => {
                definition.text = match self.ddl("VIEW", place) {
                    Ok(text) if !text.is_empty() => text,
                    _ => {
                        let found = self.names(
                            "SELECT text FROM all_views WHERE owner = :1 AND view_name = :2",
                            &[&place.schema, &place.name],
                        )?;
                        let text = found.into_iter().next().ok_or_else(gone)?;
                        format!(
                            "CREATE OR REPLACE VIEW {}.{} AS\n{}",
                            quoted(&place.schema),
                            quoted(&place.name),
                            text.trim_end()
                        )
                    }
                };
                definition.editable = true;
                definition.note = "Saving runs it as CREATE OR REPLACE. Oracle has no transaction for this: if it finds errors, LinXTerm puts the old definition back straight away.".into();
            }
            "sequence" => {
                definition.text = self.ddl("SEQUENCE", place).map_err(|_| gone())?;
                definition.note = "The statement that makes the sequence.".into();
            }
            "table" => {
                let design = self.table_design(place)?;
                let mut text = self.ddl("TABLE", place).unwrap_or_default();
                if text.is_empty() {
                    text = format!(
                        "-- DBMS_METADATA did not describe {}.{}.",
                        place.schema, place.name
                    );
                }
                for index in &design.indexes {
                    text.push_str(";\n");
                    text.push_str(&super::objects::oracle_index(place, index));
                }
                definition.text = text;
                definition.editable = true;
                definition.note = "Change its columns, types, nulls, defaults and primary key in the designer. Oracle keeps each change as it runs; the statement shows the table as Oracle describes it.".into();
                definition.table = Some(design);
            }
            _ => return Err(format!("LinXTerm does not read a {kind}'s definition.")),
        }
        Ok(definition)
    }
    fn table_design(&self, place: &Place) -> Result<TableDesign> {
        let columns = self.rows(
            "SELECT c.column_name, CASE WHEN c.data_type IN ('VARCHAR2', 'CHAR') THEN c.data_type || '(' || c.char_length || CASE WHEN c.char_used = 'C' THEN ' CHAR' ELSE ' BYTE' END || ')' WHEN c.data_type IN ('NVARCHAR2', 'NCHAR') THEN c.data_type || '(' || c.char_length || ')' WHEN c.data_type = 'RAW' THEN 'RAW(' || c.data_length || ')' WHEN c.data_type = 'NUMBER' AND c.data_precision IS NOT NULL THEN 'NUMBER(' || c.data_precision || ',' || c.data_scale || ')' WHEN c.data_type = 'NUMBER' AND c.data_scale = 0 THEN 'NUMBER(*,0)' WHEN c.data_type = 'FLOAT' THEN 'FLOAT(' || c.data_precision || ')' ELSE c.data_type END, c.nullable, c.data_default, i.generation_type, c.virtual_column FROM all_tab_cols c LEFT JOIN all_tab_identity_cols i ON i.owner = c.owner AND i.table_name = c.table_name AND i.column_name = c.column_name WHERE c.owner = :1 AND c.table_name = :2 AND c.hidden_column = 'NO' ORDER BY c.column_id",
            &[&place.schema, &place.name],
        )?;
        if columns.is_empty() {
            return Err(format!(
                "{} is not there, or this account may not see it: read the tree again.",
                place.name
            ));
        }
        let mut design = TableDesign {
            columns: columns
                .into_iter()
                .map(|cells| {
                    let cell = |i: usize| cells.get(i).cloned().flatten();
                    let name = cell(0).unwrap_or_default();
                    let default = cell(3)
                        .map(|d| d.trim().to_string())
                        .filter(|d| !d.is_empty() && !d.eq_ignore_ascii_case("NULL"));
                    let identity = cell(4).filter(|g| !g.is_empty());
                    let computed = (cell(5).as_deref() == Some("YES"))
                        .then(|| default.clone())
                        .flatten();
                    TableColumn {
                        original: Some(name.clone()),
                        name,
                        data_type: cell(1).unwrap_or_default(),
                        nullable: cell(2).as_deref() == Some("Y"),
                        default: if identity.is_some() || computed.is_some() {
                            None
                        } else {
                            default
                        },
                        default_name: None,
                        identity,
                        computed,
                    }
                })
                .collect(),
            ..Default::default()
        };
        for row in self.rows(
            "SELECT c.constraint_name, cc.column_name FROM all_constraints c JOIN all_cons_columns cc ON cc.owner = c.owner AND cc.constraint_name = c.constraint_name WHERE c.owner = :1 AND c.table_name = :2 AND c.constraint_type = 'P' ORDER BY cc.position",
            &[&place.schema, &place.name],
        )? {
            design.primary_key_name = row.first().cloned().flatten();
            design.primary_key.extend(row.get(1).cloned().flatten());
        }
        for row in self.rows(
            "SELECT i.index_name, i.uniqueness, ic.column_name, ic.descend FROM all_indexes i JOIN all_ind_columns ic ON ic.index_owner = i.owner AND ic.index_name = i.index_name WHERE i.table_owner = :1 AND i.table_name = :2 AND i.index_type = 'NORMAL' AND NOT EXISTS (SELECT 1 FROM all_constraints k WHERE k.owner = i.table_owner AND k.index_name = i.index_name AND k.constraint_type IN ('P', 'U')) ORDER BY i.index_name, ic.column_position",
            &[&place.schema, &place.name],
        )? {
            let cell = |i: usize| row.get(i).cloned().flatten().unwrap_or_default();
            let name = cell(0);
            if design.indexes.last().is_none_or(|last| last.name != name) {
                design.indexes.push(TableIndex {
                    name,
                    unique: cell(1) == "UNIQUE",
                    ..Default::default()
                });
            }
            let index = design.indexes.last_mut().expect("pushed above");
            index.keys.push((cell(2), cell(3) == "DESC"));
        }
        Ok(design)
    }
    /// Runs a change's statements in order. Oracle keeps each one as it runs: there is no
    /// transaction for these. A definition runs in the object's own schema.
    pub fn apply(&mut self, schema: &str, statements: &[String], in_schema: bool) -> Result<()> {
        if self.read_only {
            return Err("This session is read-only: its objects are not changed.".into());
        }
        // A change to an object commits whatever the tab had left open.
        if self.in_transaction() {
            return Err(
                "A transaction is open on this connection: commit or roll it back first.".into(),
            );
        }
        let previous = self.database.clone();
        let switch = in_schema && previous != schema;
        if switch {
            self.conn
                .execute(
                    &format!("ALTER SESSION SET CURRENT_SCHEMA = {}", quoted(schema)),
                    &[],
                )
                .map_err(|e| format!("Nothing was changed: {e}"))?;
        }
        let mut failed = None;
        for (done, statement) in statements.iter().enumerate() {
            if let Err(error) = self.conn.execute(statement, &[]) {
                let shown: String = statement.chars().take(400).collect();
                failed = Some(if done == 0 {
                    format!(
                        "Nothing was changed: Oracle refused it. {error}\nWhile running: {shown}"
                    )
                } else {
                    format!("Oracle refused statement {} of {}: {error}\nWhile running: {shown}\nThe {done} before it were kept, as Oracle keeps each one.", done + 1, statements.len())
                });
                break;
            }
        }
        if switch {
            let _ = self.conn.execute(
                &format!("ALTER SESSION SET CURRENT_SCHEMA = {}", quoted(&previous)),
                &[],
            );
        }
        failed.map_or(Ok(()), Err)
    }
    /// The errors Oracle found in a code object it compiled, as it lists them.
    pub fn errors(&self, place: &Place, kind: &str) -> Vec<String> {
        let types = match kind {
            "package" => "'PACKAGE', 'PACKAGE BODY'",
            "procedure" => "'PROCEDURE'",
            "function" => "'FUNCTION'",
            "trigger" => "'TRIGGER'",
            "view" => "'VIEW'",
            _ => return Vec::new(),
        };
        self.names(
            &format!("SELECT type || ' line ' || line || ', column ' || position || ': ' || text FROM all_errors WHERE owner = :1 AND name = :2 AND type IN ({types}) AND attribute = 'ERROR' ORDER BY sequence"),
            &[&place.schema, &place.name],
        )
        .unwrap_or_default()
    }
    /// LinXTerm's own transaction statements: Oracle begins a transaction by itself, so BEGIN only
    /// stops LinXTerm committing after each statement.
    pub fn execute(&mut self, sql: &str) -> Result<()> {
        match sql {
            "BEGIN" => {
                self.by_hand = true;
                Ok(())
            }
            "COMMIT" => {
                self.conn.commit().map_err(|e| e.to_string())?;
                self.by_hand = false;
                Ok(())
            }
            "ROLLBACK" => {
                self.conn.rollback().map_err(|e| e.to_string())?;
                self.by_hand = false;
                Ok(())
            }
            other => self
                .conn
                .execute(other, &[])
                .map(|_| ())
                .map_err(|e| e.to_string()),
        }
    }
    pub fn in_transaction(&self) -> bool {
        self.by_hand
            || self
                .one("SELECT dbms_transaction.local_transaction_id FROM dual")
                .is_some()
    }
    pub fn use_database(&mut self, name: &str) -> Result<()> {
        self.conn
            .execute(
                &format!("ALTER SESSION SET CURRENT_SCHEMA = {}", quoted(name)),
                &[],
            )
            .map_err(|e| e.to_string())?;
        self.database = name.into();
        Ok(())
    }
    pub fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        if self.read_only && super::sql::changes_data("oracle", sql) {
            return Err("This session is read-only, and this script may change data. LinXTerm runs only what it reads as reading, in a read-only transaction.".into());
        }
        self.run_as(shared, sql, out, self.read_only)
    }
    /// Runs a script that is only to read: in a read-only transaction, unless one is open that must stay.
    pub fn query_reading(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        let guarded = self.read_only || !self.in_transaction();
        self.run_as(shared, sql, out, guarded)
    }
    fn run_as(
        &mut self,
        shared: &Shared,
        sql: &str,
        out: &mut Collector,
        read_only: bool,
    ) -> Result<()> {
        if read_only {
            // The server refuses changes in a read-only transaction; it is rolled back after.
            let _ = self.conn.rollback();
            self.conn
                .execute("SET TRANSACTION READ ONLY", &[])
                .map_err(|e| e.to_string())?;
        }
        shared.set_canceller(Some(self.canceller()));
        let outcome = self.run(shared, sql, out, read_only);
        shared.set_canceller(None);
        if read_only {
            let _ = self.conn.rollback();
        }
        outcome
    }
    fn run(
        &mut self,
        shared: &Shared,
        sql: &str,
        out: &mut Collector,
        read_only: bool,
    ) -> Result<()> {
        for statement in statements(sql) {
            if shared.cancelled() {
                return Err("Stopped.".into());
            }
            let ran = self.statement(shared, &statement, out);
            self.printed(out);
            ran?;
            // As other tools do, each statement is kept unless a person commits by hand.
            if !self.by_hand && !read_only {
                self.conn.commit().map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    fn statement(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        let mut stmt = self
            .conn
            .statement(sql)
            .build()
            .map_err(|e| e.to_string())?;
        if stmt.is_query() {
            let rows = stmt.query(&[]).map_err(|e| e.to_string())?;
            out.begin(
                rows.column_info()
                    .iter()
                    .map(|c| Column {
                        name: c.name().to_string(),
                        kind: c.oracle_type().to_string(),
                    })
                    .collect(),
            )?;
            for row in rows {
                if shared.cancelled() {
                    return Err("Stopped.".into());
                }
                let row = row.map_err(|e| e.to_string())?;
                if !out.row(row.sql_values().iter().map(text).collect()) {
                    break;
                }
            }
        } else {
            stmt.execute(&[]).map_err(|e| e.to_string())?;
            if stmt.is_dml() {
                out.affected(stmt.row_count().map_err(|e| e.to_string())?);
            }
        }
        Ok(())
    }
    /// What the statement printed with DBMS_OUTPUT, as messages.
    fn printed(&self, out: &mut Collector) {
        let Ok(mut stmt) = self
            .conn
            .statement("BEGIN DBMS_OUTPUT.GET_LINE(:1, :2); END;")
            .build()
        else {
            return;
        };
        for _ in 0..200 {
            if stmt
                .execute(&[&OracleType::Varchar2(32767), &OracleType::Number(0, 0)])
                .is_err()
            {
                return;
            }
            if stmt.bind_value::<_, i32>(2).unwrap_or(1) != 0 {
                return;
            }
            out.message(
                stmt.bind_value::<_, Option<String>>(1)
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            );
        }
    }
}
