//! Editing a database's objects: a code object's definition (a procedure, function,
//! view or trigger) read from the server, changed in the editor and saved; and a table's columns,
//! types, nulls, defaults and primary key changed in a designer. What will run is planned here,
//! without the server, so that a person (or the approval list, for an agent) sees the statements
//! before they run. They run in one transaction where the engine allows one, after LinXTerm has
//! checked that nobody changed the object since it was opened; the old definition is kept, and
//! Undo plans the way back in the same way. A read-only session refuses every change.
//!
//! SQL Server, PostgreSQL, MariaDB and MySQL, and SQLite's views and triggers are edited so. Oracle
//! has no transaction for these: each statement is kept as it runs, a definition
//! Oracle finds errors in is replaced by the old one at once, and a table change that stops part way
//! keeps what ran so that Undo can put it back.
use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, String>;

/// The most a definition may be, as the editor takes it.
pub const MOST_TEXT: usize = 1024 * 1024;
const MOST_COLUMNS: usize = 1024;
const MOST_NAME: usize = 128;

/// One object, as read from the server: its definition, or a table's design and the statement that
/// would make it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Definition {
    /// procedure, function, view, trigger or table.
    pub kind: String,
    pub path: Vec<String>,
    pub database: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub schema: String,
    pub name: String,
    /// The definition as the server keeps it; for a table, the statement that would make it.
    pub text: String,
    /// Whether LinXTerm can change it.
    pub editable: bool,
    /// Why it cannot be changed, or what saving does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// A table's columns and primary key, for the designer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableDesign>,
}

/// A table's column in the designer.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TableColumn {
    pub name: String,
    /// The column's name on the server, for a column already there; none for a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    /// As the engine writes it, such as nvarchar(40) or decimal(10,2).
    pub data_type: String,
    pub nullable: bool,
    /// The default's expression, as the server keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The default's constraint, for SQL Server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_name: Option<String>,
    /// An identity column's seed and increment, such as "1,1"; not changed by the designer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// A computed column's expression; not changed by the designer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computed: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TableDesign {
    pub columns: Vec<TableColumn>,
    /// The primary key's columns, in order; empty for none.
    #[serde(default)]
    pub primary_key: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_key_name: Option<String>,
    /// CLUSTERED or NONCLUSTERED, for SQL Server's key.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub primary_key_kind: String,
    /// The table's indexes, apart from its keys. The designer does not change them; a change to a
    /// column one uses drops it first and makes it again after.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<TableIndex>,
    /// The table's triggers, as the statements that make them (SQLite, which makes a table again
    /// to change it, and its triggers with it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
}

/// An index on a table, its columns named as the design names them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TableIndex {
    pub name: String,
    pub unique: bool,
    /// CLUSTERED or NONCLUSTERED.
    pub kind: String,
    /// Each key column, and whether it is in descending order.
    pub keys: Vec<(String, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub included: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// The statement that makes it, as the engine writes it (PostgreSQL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
}

impl TableIndex {
    fn uses(&self, column: &str) -> bool {
        self.keys.iter().any(|(k, _)| k == column) || self.included.iter().any(|c| c == column)
    }
    /// The statement that makes it on `table` (schema.name).
    pub fn statement(&self, table: &str) -> String {
        let mut line = format!(
            "CREATE {}{} INDEX {} ON {table} ({})",
            if self.unique { "UNIQUE " } else { "" },
            if self.kind.is_empty() {
                "NONCLUSTERED"
            } else {
                &self.kind
            },
            bracket(&self.name),
            self.keys
                .iter()
                .map(|(k, desc)| format!("{} {}", bracket(k), if *desc { "DESC" } else { "ASC" }))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if !self.included.is_empty() {
            line.push_str(&format!(
                " INCLUDE ({})",
                self.included
                    .iter()
                    .map(|c| bracket(c))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(filter) = &self.filter {
            line.push_str(&format!(" WHERE {filter}"));
        }
        line
    }
}

impl TableDesign {
    /// The same table as the server describes it, whatever the designer's own notes say.
    pub fn same_as(&self, other: &TableDesign) -> bool {
        let shape = |d: &TableDesign| {
            (
                d.columns
                    .iter()
                    .map(|c| {
                        (
                            c.name.clone(),
                            same_type(&c.data_type),
                            c.nullable,
                            c.default.as_deref().map(str::trim).map(str::to_string),
                            c.identity.clone(),
                            c.computed.clone(),
                        )
                    })
                    .collect::<Vec<_>>(),
                d.primary_key.clone(),
            )
        };
        shape(self) == shape(other)
    }
}

/// What saving will do: the statements, in order, and what a person should know first.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Plan {
    pub statements: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub summary: String,
}

/// A change made from this tab, kept so that it can be undone.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Change {
    pub id: u64,
    pub kind: String,
    pub path: Vec<String>,
    pub name: String,
    /// Seconds since 1970.
    pub at: u64,
    pub statements: Vec<String>,
    /// The change this one undid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_of: Option<u64>,
    pub undone: bool,
    /// The definition before and after, as the server gave it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub before_text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_table: Option<TableDesign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_table: Option<TableDesign>,
    /// A table's columns kept: the name before, and after.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renames: Vec<(String, String)>,
}

/// Where an object is: its database, schema (where the engine has them) and name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub database: String,
    pub schema: String,
    pub name: String,
}

/// The kinds of object each engine's definitions are edited for.
pub fn code_kinds(engine: &str) -> &'static [&'static str] {
    match engine {
        "sqlserver" => &["procedure", "function", "view", "trigger"],
        "oracle" => &["procedure", "function", "view", "trigger", "package"],
        "postgresql" => &["procedure", "function", "view", "trigger"],
        "mysql" => &["procedure", "function", "view", "trigger"],
        "sqlite" => &["view", "trigger"],
        _ => &[],
    }
}

/// Whether the engine's tables are changed in the designer.
pub fn designs_tables(engine: &str) -> bool {
    ["sqlserver", "oracle", "postgresql", "mysql", "sqlite"].contains(&engine)
}

/// The kinds of object whose definition or statement is read.
pub fn readable(engine: &str, kind: &str) -> bool {
    match engine {
        "sqlserver" => ["procedure", "function", "view", "trigger", "table"].contains(&kind),
        "postgresql" => [
            "procedure",
            "function",
            "view",
            "trigger",
            "table",
            "sequence",
        ]
        .contains(&kind),
        "mysql" => ["procedure", "function", "view", "trigger", "table"].contains(&kind),
        "oracle" => [
            "procedure",
            "function",
            "view",
            "trigger",
            "package",
            "table",
            "sequence",
        ]
        .contains(&kind),
        "sqlite" => ["view", "trigger", "table", "index"].contains(&kind),
        _ => false,
    }
}

/// Where a tree path points, for the engine.
pub fn place(engine: &str, path: &[String]) -> Result<Place> {
    let bad = || "Choose an object in the tree.".to_string();
    match (engine, path) {
        ("sqlserver" | "postgresql", [db, schema, _, name]) => Ok(Place {
            database: db.clone(),
            schema: schema.clone(),
            name: name.clone(),
        }),
        // Oracle's tree starts with schemas.
        ("oracle", [schema, _, name]) => Ok(Place {
            database: String::new(),
            schema: schema.clone(),
            name: name.clone(),
        }),
        // MariaDB's and MySQL's databases stand for schemas.
        ("sqlite" | "mysql", [db, _, name]) => Ok(Place {
            database: db.clone(),
            schema: String::new(),
            name: name.clone(),
        }),
        ("sqlserver" | "sqlite" | "oracle" | "postgresql" | "mysql", _) => Err(bad()),
        _ => Err(not_yet(engine)),
    }
}

pub fn not_yet(engine: &str) -> String {
    let name = super::ENGINES
        .iter()
        .find(|e| e.0 == engine)
        .map_or(engine, |e| e.1);
    format!("Editing {name} objects is not there yet; its objects can be read and queried.")
}

/// Line endings as the editor writes them, for comparing what was opened with what is there now.
pub fn same_text(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n").trim_end() == b.replace("\r\n", "\n").trim_end()
}

fn same_type(t: &str) -> String {
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" (", "(")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(", ", ",")
        .to_lowercase()
}

pub fn bracket(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

fn sqlite_quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn n_string(text: &str) -> String {
    format!("N'{}'", text.replace('\'', "''"))
}

/// Skips spaces and comments: `--` to the end of the line, and `/* */`, which T-SQL nests.
fn skip_trivia(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    loop {
        while i < b.len() && (b[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        if s[i..].starts_with("--") {
            i = s[i..].find('\n').map_or(s.len(), |n| i + n + 1);
        } else if s[i..].starts_with("/*") {
            let mut depth = 0usize;
            while i < b.len() {
                if s[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                } else if s[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += s[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
        } else {
            return i;
        }
    }
}

/// A keyword at `i`, in capitals, and where it ends.
fn word_at(s: &str, i: usize) -> Option<(String, usize)> {
    let end = s[i..]
        .find(|c: char| !(c.is_ascii_alphabetic() || c == '_'))
        .map_or(s.len(), |n| i + n);
    (end > i).then(|| (s[i..end].to_ascii_uppercase(), end))
}

/// A name at `i`: [bracketed], "quoted", `quoted` or bare, and where it ends.
fn identifier_at(s: &str, i: usize) -> Option<(String, usize)> {
    let rest = &s[i..];
    let close = match rest.chars().next()? {
        '[' => ']',
        '"' => '"',
        '`' => '`',
        _ => {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || "_@#$".contains(c)))
                .unwrap_or(rest.len());
            return (end > 0).then(|| (rest[..end].to_string(), i + end));
        }
    };
    let mut name = String::new();
    let mut chars = rest.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        if c == close {
            if chars.peek().map(|(_, n)| *n) == Some(close) {
                chars.next();
                name.push(close);
                continue;
            }
            return Some((name, i + at + 1));
        }
        name.push(c);
    }
    None
}

/// A name with its qualifiers: schema.name, or database.schema.name.
fn qualified_at(s: &str, i: usize) -> Option<(Vec<String>, usize)> {
    let (first, mut end) = identifier_at(s, i)?;
    let mut parts = vec![first];
    loop {
        let at = skip_trivia(s, end);
        if !s[at..].starts_with('.') {
            return Some((parts, end));
        }
        let (next, after) = identifier_at(s, skip_trivia(s, at + 1))?;
        parts.push(next);
        end = after;
    }
}

fn kind_word(kind: &str) -> &'static str {
    match kind {
        "procedure" => "procedure",
        "function" => "function",
        "view" => "view",
        "trigger" => "trigger",
        "package" => "package",
        _ => "object",
    }
}

/// Plans saving a code object's new definition.
pub fn plan_code(engine: &str, kind: &str, place: &Place, text: &str) -> Result<Plan> {
    if !code_kinds(engine).contains(&kind) {
        return Err(match engine {
            "sqlserver" | "sqlite" | "oracle" | "postgresql" | "mysql" => {
                format!("A {} is not edited here.", kind_word(kind))
            }
            _ => not_yet(engine),
        });
    }
    if text.trim().is_empty() {
        return Err("Write the definition first.".into());
    }
    if text.len() > MOST_TEXT || text.contains('\0') {
        return Err("A definition may be up to 1 MiB of text.".into());
    }
    match engine {
        "sqlserver" => plan_sqlserver_code(kind, place, text),
        "oracle" => plan_oracle_code(kind, place, text),
        "postgresql" => plan_postgres_code(kind, place, text),
        "mysql" => plan_mysql_code(kind, place, text),
        _ => plan_sqlite_code(kind, place, text),
    }
}

fn plan_sqlserver_code(kind: &str, place: &Place, text: &str) -> Result<Plan> {
    if text.lines().any(|l| {
        let l = l.trim().to_ascii_uppercase();
        l == "GO"
            || l.strip_prefix("GO ")
                .is_some_and(|n| n.trim().chars().all(|c| c.is_ascii_digit()))
    }) {
        return Err("Save one object at a time, without GO: GO separates batches in a script, not in a definition.".into());
    }
    let start = skip_trivia(text, 0);
    let (first, after_first) =
        word_at(text, start).ok_or("Start the definition with CREATE or ALTER.")?;
    let body = match first.as_str() {
        "CREATE" => {
            let at = skip_trivia(text, after_first);
            match word_at(text, at) {
                Some((or, after_or)) if or == "OR" => {
                    let at = skip_trivia(text, after_or);
                    match word_at(text, at) {
                        Some((alter, after)) if alter == "ALTER" => after,
                        _ => return Err("CREATE OR is followed by ALTER.".into()),
                    }
                }
                _ => after_first,
            }
        }
        "ALTER" => after_first,
        _ => return Err("Start the definition with CREATE or ALTER.".into()),
    };
    let at = skip_trivia(text, body);
    let (what, after_what) = word_at(text, at).ok_or("Name what the definition makes.")?;
    let said = match what.as_str() {
        "PROC" | "PROCEDURE" => "procedure",
        "FUNCTION" => "function",
        "VIEW" => "view",
        "TRIGGER" => "trigger",
        _ => "",
    };
    if said != kind {
        return Err(format!(
            "This is a {}: its definition makes a {}, not {}.",
            kind_word(kind),
            kind_word(kind),
            if said.is_empty() {
                what.to_lowercase()
            } else {
                format!("a {said}")
            }
        ));
    }
    let (parts, _) = qualified_at(text, skip_trivia(text, after_what))
        .ok_or("Name the object after its kind.")?;
    let (schema, name) = match parts.as_slice() {
        [name] => (None, name),
        [schema, name] => (Some(schema), name),
        _ => {
            return Err(
                "A database is not named here: the object is saved in its own database.".into(),
            )
        }
    };
    if !name.eq_ignore_ascii_case(&place.name) {
        return Err(format!(
            "The definition names {name}, not {}. Saving changes this {} only; write a new one as a query.",
            place.name,
            kind_word(kind)
        ));
    }
    match schema {
        Some(schema) if !schema.eq_ignore_ascii_case(&place.schema) => {
            return Err(format!(
                "The definition names the schema {schema}, not {}.",
                place.schema
            ))
        }
        None if !place.schema.eq_ignore_ascii_case("dbo") => {
            return Err(format!(
                "Name the schema as well: {}.{}.",
                bracket(&place.schema),
                bracket(&place.name)
            ))
        }
        _ => {}
    }
    let statement = format!("{}CREATE OR ALTER {}", &text[..start], &text[at..]);
    Ok(Plan {
        statements: vec![statement],
        warnings: Vec::new(),
        summary: format!(
            "Runs in {} as CREATE OR ALTER, in a transaction kept only if it succeeds. The old definition is kept so that Undo can put it back.",
            bracket(&place.database)
        ),
    })
}

/// Oracle: each part of the text (a package's specification, then its body, after a line holding
/// only "/") is saved as CREATE OR REPLACE, in the object's own schema.
fn plan_oracle_code(kind: &str, place: &Place, text: &str) -> Result<Plan> {
    let parts = super::oracledb::statements(text);
    if parts.is_empty() {
        return Err("Write the definition first.".into());
    }
    let most = if kind == "package" { 2 } else { 1 };
    if parts.len() > most {
        return Err(if kind == "package" {
            "A package is its specification and its body, with a line holding only / between them."
                .into()
        } else {
            format!(
                "Save one {} at a time: the text holds {} statements.",
                kind_word(kind),
                parts.len()
            )
        });
    }
    let mut statements = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let start = skip_trivia(part, 0);
        let mut at = match word_at(part, start) {
            Some((create, after)) if create == "CREATE" => after,
            _ => return Err("Start the definition with CREATE.".into()),
        };
        // CREATE OR REPLACE is written again; what follows it (EDITIONABLE, FORCE) is kept.
        let mut rest = skip_trivia(part, at);
        if let Some((or, after_or)) = word_at(part, rest) {
            if or == "OR" {
                match word_at(part, skip_trivia(part, after_or)) {
                    Some((replace, after)) if replace == "REPLACE" => {
                        at = after;
                        rest = skip_trivia(part, at);
                    }
                    _ => return Err("CREATE OR is followed by REPLACE.".into()),
                }
            }
        }
        let mut word = rest;
        let (what, after_what) = loop {
            let (w, end) = word_at(part, word).ok_or("Name what the definition makes.")?;
            if ["EDITIONABLE", "NONEDITIONABLE", "EDITIONING", "FORCE", "NO"].contains(&w.as_str())
            {
                word = skip_trivia(part, end);
                continue;
            }
            break (w, end);
        };
        let said = match what.as_str() {
            "PROCEDURE" => "procedure",
            "FUNCTION" => "function",
            "VIEW" => "view",
            "TRIGGER" => "trigger",
            "PACKAGE" => "package",
            _ => "",
        };
        if said != kind {
            return Err(format!(
                "This is a {}: its definition makes a {}, not {}.",
                kind_word(kind),
                kind_word(kind),
                if said.is_empty() {
                    what.to_lowercase()
                } else {
                    format!("a {said}")
                }
            ));
        }
        let mut name_at = skip_trivia(part, after_what);
        let body = matches!(word_at(part, name_at), Some((b, _)) if b == "BODY");
        if body {
            name_at = skip_trivia(part, word_at(part, name_at).map_or(name_at, |w| w.1));
        }
        if kind == "package" && body != (index == 1) {
            return Err("A package's specification comes first, then its body.".into());
        }
        let (names, _) = qualified_at(part, name_at).ok_or("Name the object after its kind.")?;
        let (schema, name) = match names.as_slice() {
            [name] => (None, name),
            [schema, name] => (Some(schema), name),
            _ => return Err("Name the object as schema.name at most.".into()),
        };
        if !name.eq_ignore_ascii_case(&place.name) {
            return Err(format!(
                "The definition names {name}, not {}. Saving changes this {} only; write a new one as a query.",
                place.name,
                kind_word(kind)
            ));
        }
        if let Some(schema) = schema {
            if !schema.eq_ignore_ascii_case(&place.schema) {
                return Err(format!(
                    "The definition names the schema {schema}, not {}.",
                    place.schema
                ));
            }
        }
        statements.push(format!(
            "{}CREATE OR REPLACE {}",
            &part[..start],
            part[rest..].trim_end()
        ));
    }
    if kind == "package" && statements.len() == 1 {
        // A specification alone keeps no body: Oracle would leave the old body to be checked again.
    }
    Ok(Plan {
        statements,
        warnings: vec!["Oracle has no transaction for this: it keeps the new definition as soon as it runs. If Oracle finds errors in it, LinXTerm puts the old definition back straight away and shows them.".into()],
        summary: format!(
            "Runs as CREATE OR REPLACE in the schema {}. The old definition is kept so that Undo can put it back.",
            place.schema
        ),
    })
}

/// A PostgreSQL trigger's name in the tree: "trigger ON table".
pub fn postgres_trigger(name: &str) -> Option<(&str, &str)> {
    name.split_once(" ON ")
}

/// PostgreSQL: a function, procedure or view saved as CREATE OR REPLACE, and a trigger dropped and
/// made again, in one transaction.
fn plan_postgres_code(kind: &str, place: &Place, text: &str) -> Result<Plan> {
    let start = skip_trivia(text, 0);
    let mut at = match word_at(text, start) {
        Some((create, after)) if create == "CREATE" => after,
        _ => return Err("Start the definition with CREATE.".into()),
    };
    let mut rest = skip_trivia(text, at);
    if let Some((or, after_or)) = word_at(text, rest) {
        if or == "OR" {
            match word_at(text, skip_trivia(text, after_or)) {
                Some((replace, after)) if replace == "REPLACE" => {
                    at = after;
                    rest = skip_trivia(text, at);
                }
                _ => return Err("CREATE OR is followed by REPLACE.".into()),
            }
        }
    }
    let mut word = rest;
    let (what, after_what) = loop {
        let (w, end) = word_at(text, word).ok_or("Name what the definition makes.")?;
        if ["CONSTRAINT", "TEMP", "TEMPORARY", "RECURSIVE"].contains(&w.as_str()) {
            if w != "CONSTRAINT" {
                return Err("A temporary or recursive view is written as a query.".into());
            }
            word = skip_trivia(text, end);
            continue;
        }
        break (w, end);
    };
    let said = match what.as_str() {
        "FUNCTION" => "function",
        "PROCEDURE" => "procedure",
        "VIEW" => "view",
        "TRIGGER" => "trigger",
        "MATERIALIZED" => "materialized view",
        _ => "",
    };
    if said != kind {
        return Err(format!(
            "This is a {}: its definition makes a {}, not {}.",
            kind_word(kind),
            kind_word(kind),
            if said.is_empty() {
                what.to_lowercase()
            } else {
                format!("a {said}")
            }
        ));
    }
    let (names, _) = qualified_at(text, skip_trivia(text, after_what))
        .ok_or("Name the object after its kind.")?;
    let (schema, name) = match names.as_slice() {
        [name] => (None, name),
        [schema, name] => (Some(schema), name),
        _ => return Err("Name the object as schema.name at most.".into()),
    };
    // A function's or procedure's name in the tree carries its arguments.
    let (wanted, table) = match kind {
        "trigger" => postgres_trigger(&place.name)
            .map(|(t, table)| (t.to_string(), Some(table.to_string())))
            .ok_or("Choose a trigger in the tree.")?,
        _ => (place.name.split('(').next().unwrap_or("").to_string(), None),
    };
    if !name.eq_ignore_ascii_case(&wanted) {
        return Err(format!(
            "The definition names {name}, not {wanted}. Saving changes this {} only; write a new one as a query.",
            kind_word(kind)
        ));
    }
    if let Some(schema) = schema {
        if kind == "trigger" || !schema.eq_ignore_ascii_case(&place.schema) {
            return Err(if kind == "trigger" {
                "A trigger takes the schema of its table: leave the schema out of its name.".into()
            } else {
                format!(
                    "The definition names the schema {schema}, not {}.",
                    place.schema
                )
            });
        }
    } else if kind != "trigger" {
        return Err(format!(
            "Name the schema as well: {}.{wanted}.",
            oracle_quote(&place.schema)
        ));
    }
    let body = text.trim_end().trim_end_matches(';').trim_end();
    let statements = match table {
        Some(table) => vec![
            format!(
                "DROP TRIGGER {} ON {}.{}",
                oracle_quote(&wanted),
                oracle_quote(&place.schema),
                oracle_quote(&table)
            ),
            format!("{}CREATE {}", &body[..start], &body[rest..]),
        ],
        None => vec![format!(
            "{}CREATE OR REPLACE {}",
            &body[..start],
            &body[rest..]
        )],
    };
    Ok(Plan {
        statements,
        warnings: Vec::new(),
        summary: "Runs in one transaction, kept only if it succeeds. Changing a function's or procedure's arguments is refused, as it would make a second one beside it. The old definition is kept so that Undo can put it back.".into(),
    })
}

pub fn backtick(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// MariaDB and MySQL: a view saved as CREATE OR REPLACE; a procedure, function or trigger dropped
/// and made again. These keep each statement as it runs: if the new one is refused, the old one is
/// put back at once.
fn plan_mysql_code(kind: &str, place: &Place, text: &str) -> Result<Plan> {
    let start = skip_trivia(text, 0);
    let mut at = match word_at(text, start) {
        Some((create, after)) if create == "CREATE" => skip_trivia(text, after),
        _ => return Err("Start the definition with CREATE.".into()),
    };
    // What SHOW CREATE writes before the kind: OR REPLACE, ALGORITHM = …, DEFINER = …, SQL SECURITY ….
    let (what, after_what) = loop {
        let (w, end) = word_at(text, at).ok_or("Name what the definition makes.")?;
        let mut next = skip_trivia(text, end);
        match w.as_str() {
            "OR" | "REPLACE" | "AGGREGATE" | "SQL" | "SECURITY" | "DEFINER" | "INVOKER"
            | "MERGE" | "TEMPTABLE" | "UNDEFINED" => {
                if (w == "DEFINER" || w == "ALGORITHM") && text[next..].starts_with('=') {
                    next = skip_trivia(text, next + 1);
                    if w == "DEFINER" {
                        // `user`@`host`, or CURRENT_USER.
                        let (_, mut end) =
                            identifier_at(text, next).ok_or("Write the definer as user@host.")?;
                        if text[end..].starts_with("()") {
                            end += 2;
                        }
                        if text[end..].starts_with('@') {
                            end = identifier_at(text, end + 1)
                                .ok_or("Write the definer as user@host.")?
                                .1;
                        }
                        next = skip_trivia(text, end);
                    }
                }
                at = next;
            }
            "ALGORITHM" => {
                next = skip_trivia(text, next + usize::from(text[next..].starts_with('=')));
                at = skip_trivia(text, word_at(text, next).map_or(next, |w| w.1));
            }
            _ => break (w, end),
        }
    };
    let said = match what.as_str() {
        "PROCEDURE" => "procedure",
        "FUNCTION" => "function",
        "VIEW" => "view",
        "TRIGGER" => "trigger",
        _ => "",
    };
    if said != kind {
        return Err(format!(
            "This is a {}: its definition makes a {}, not {}.",
            kind_word(kind),
            kind_word(kind),
            if said.is_empty() {
                what.to_lowercase()
            } else {
                format!("a {said}")
            }
        ));
    }
    let mut name_at = skip_trivia(text, after_what);
    if matches!(word_at(text, name_at), Some((w, _)) if w == "IF") {
        return Err("Leave out IF NOT EXISTS: the old definition is replaced.".into());
    }
    let (names, _) = qualified_at(text, name_at).ok_or("Name the object after its kind.")?;
    name_at = 0;
    let _ = name_at;
    let (database, name) = match names.as_slice() {
        [name] => (None, name),
        [database, name] => (Some(database), name),
        _ => return Err("Name the object as database.name at most.".into()),
    };
    if !name.eq_ignore_ascii_case(&place.name) {
        return Err(format!(
            "The definition names {name}, not {}. Saving changes this {} only; write a new one as a query.",
            place.name,
            kind_word(kind)
        ));
    }
    if let Some(database) = database {
        if !database.eq_ignore_ascii_case(&place.database) {
            return Err(format!(
                "The definition names the database {database}, not {}.",
                place.database
            ));
        }
    }
    let body = text.trim_end().trim_end_matches(';').trim_end().to_string();
    if kind == "view" {
        let rest = skip_trivia(text, word_at(text, start).map_or(start, |w| w.1));
        let replaced = if matches!(word_at(text, rest), Some((w, _)) if w == "OR") {
            body.clone()
        } else {
            format!("{}CREATE OR REPLACE {}", &body[..start], &body[rest..])
        };
        return Ok(Plan {
            statements: vec![replaced],
            warnings: Vec::new(),
            summary: "Runs as CREATE OR REPLACE VIEW in its own database. The old definition is kept so that Undo can put it back.".into(),
        });
    }
    Ok(Plan {
        statements: vec![
            format!(
                "DROP {} IF EXISTS {}.{}",
                kind.to_ascii_uppercase(),
                backtick(&place.database),
                backtick(&place.name)
            ),
            body,
        ],
        warnings: vec!["MariaDB and MySQL have no transaction for this: the old one is dropped and the new one made. If the new one is refused, LinXTerm puts the old one back straight away.".into()],
        summary: "Runs in its own database. The old definition is kept so that Undo can put it back.".into(),
    })
}

fn plan_sqlite_code(kind: &str, place: &Place, text: &str) -> Result<Plan> {
    let start = skip_trivia(text, 0);
    let mut at = match word_at(text, start) {
        Some((create, after)) if create == "CREATE" => skip_trivia(text, after),
        _ => return Err("Start the definition with CREATE.".into()),
    };
    if let Some((temp, after)) = word_at(text, at) {
        if temp == "TEMP" || temp == "TEMPORARY" {
            return Err(
                "A temporary object lasts only for its own connection; it is not saved here."
                    .into(),
            );
        }
        let said = match temp.as_str() {
            "VIEW" => "view",
            "TRIGGER" => "trigger",
            _ => "",
        };
        if said != kind {
            return Err(format!(
                "This is a {}: its definition makes a {}.",
                kind_word(kind),
                kind_word(kind)
            ));
        }
        at = skip_trivia(text, after);
    }
    if let Some((word, after)) = word_at(text, at) {
        if word == "IF" {
            return Err("Leave out IF NOT EXISTS: the old definition is replaced.".into());
        }
        let _ = after;
    }
    let (parts, _) = qualified_at(text, at).ok_or("Name the object after its kind.")?;
    let (schema, name) = match parts.as_slice() {
        [name] => (None, name),
        [schema, name] => (Some(schema), name),
        _ => return Err("Name the object as schema.name at most.".into()),
    };
    if !name.eq_ignore_ascii_case(&place.name) {
        return Err(format!(
            "The definition names {name}, not {}. Saving changes this {} only.",
            place.name,
            kind_word(kind)
        ));
    }
    let in_place = match schema {
        Some(schema) => schema.eq_ignore_ascii_case(&place.database),
        None => place.database == "main",
    };
    if !in_place {
        return Err(format!(
            "Name it {}.{}, in the database it is in.",
            sqlite_quote(&place.database),
            sqlite_quote(&place.name)
        ));
    }
    let drop = format!(
        "DROP {} {}.{}",
        kind.to_ascii_uppercase(),
        sqlite_quote(&place.database),
        sqlite_quote(&place.name)
    );
    Ok(Plan {
        statements: vec![drop, text.trim_end().trim_end_matches(';').to_string()],
        warnings: Vec::new(),
        summary: "SQLite has no ALTER for this: the old one is dropped and the new one made, in one transaction kept only if both succeed. The old definition is kept so that Undo can put it back.".into(),
    })
}

/// A type as SQL Server writes it: a name, perhaps schema-qualified, and its size.
fn valid_type(t: &str) -> bool {
    let t = t.trim();
    if t.is_empty() || t.len() > 160 {
        return false;
    }
    let (name, size) = match t.find('(') {
        Some(open) => (&t[..open], Some(&t[open..])),
        None => (t, None),
    };
    let name_ok = name.trim().split('.').all(|part| {
        let part = part.trim();
        let inner = part
            .strip_prefix('[')
            .and_then(|p| p.strip_suffix(']'))
            .unwrap_or(part);
        !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == ' ')
            && (part.starts_with('[') || !inner.contains(' '))
    });
    let size_ok = size.is_none_or(|s| {
        let inner = s.trim().strip_prefix('(').and_then(|s| s.strip_suffix(')'));
        inner.is_some_and(|inner| {
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            (1..=2).contains(&parts.len())
                && parts.iter().all(|p| {
                    p.eq_ignore_ascii_case("max")
                        || (!p.is_empty() && p.len() <= 10 && p.chars().all(|c| c.is_ascii_digit()))
                })
        })
    });
    name_ok && size_ok
}

/// A type as Oracle writes it: words, a size, and nothing that could end the statement.
fn valid_oracle_type(t: &str) -> bool {
    let t = t.trim();
    if t.is_empty() || t.len() > 80 || !t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let mut depth = 0i32;
    for c in t.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            c if c.is_ascii_alphanumeric() || " _,*".contains(c) => {}
            _ => return false,
        }
    }
    depth == 0
}

fn oracle_quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The name a column is given in Oracle: one written as an unquoted name would be (letters, digits,
/// _, $ and #) is in capitals, as Oracle keeps those; a name already in the table is kept as it is.
pub fn oracle_name(column: &TableColumn) -> String {
    let simple = column
        .name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && column
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_$#".contains(c));
    if column.original.as_deref() == Some(column.name.as_str()) || !simple {
        column.name.clone()
    } else {
        column.name.to_uppercase()
    }
}

fn oracle_type(column: &TableColumn) -> String {
    match &column.identity {
        Some(generated) => format!(
            "{} GENERATED {} AS IDENTITY",
            column.data_type.trim(),
            generated.trim()
        ),
        None => column.data_type.trim().to_string(),
    }
}

/// Oracle's table change: each statement is kept as it runs, so the plan says so.
fn plan_oracle_table(place: &Place, before: &TableDesign, after: &TableDesign) -> Result<Plan> {
    let table = format!(
        "{}.{}",
        oracle_quote(&place.schema),
        oracle_quote(&place.name)
    );
    let alter = |rest: String| format!("ALTER TABLE {table} {rest}");
    let renamed = |old: &str| -> Option<&TableColumn> {
        after
            .columns
            .iter()
            .find(|c| c.original.as_deref() == Some(old))
    };
    // A name in the design after, as the table will have it.
    let final_of = |name: &String| -> Option<String> {
        after
            .columns
            .iter()
            .find(|c| &c.name == name)
            .or_else(|| renamed(name))
            .map(oracle_name)
    };
    let find_before = |name: &str| before.columns.iter().find(|c| c.name == name);
    let mut statements = Vec::new();
    let mut warnings = vec!["Oracle has no transaction for this: each statement is kept as it runs. If one fails, those before it stay; LinXTerm then reads the table again and keeps what changed, so that Undo can put it back.".to_string()];
    let dropped: Vec<&str> = before
        .columns
        .iter()
        .filter(|c| renamed(&c.name).is_none())
        .map(|c| c.name.as_str())
        .collect();
    let mut wanted: Vec<TableIndex> = Vec::new();
    for index in &after.indexes {
        let keys: Option<Vec<(String, bool)>> = index
            .keys
            .iter()
            .map(|(k, desc)| final_of(k).map(|k| (k, *desc)))
            .collect();
        match keys {
            Some(keys) => wanted.push(TableIndex {
                keys,
                ..index.clone()
            }),
            None => warnings.push(format!(
                "The index {} uses a column that is dropped, so it is dropped too.",
                index.name
            )),
        }
    }
    let as_after = |index: &TableIndex| -> Option<TableIndex> {
        let keys: Option<Vec<(String, bool)>> = index
            .keys
            .iter()
            .map(|(k, desc)| renamed(k).map(|c| (oracle_name(c), *desc)))
            .collect();
        Some(TableIndex {
            keys: keys?,
            ..index.clone()
        })
    };
    let mut dropped_indexes = Vec::new();
    for index in &before.indexes {
        let kept = !dropped.iter().any(|c| index.uses(c))
            && as_after(index).is_some_and(|mine| wanted.contains(&mine));
        if !kept {
            statements.push(format!(
                "DROP INDEX {}.{}",
                oracle_quote(&place.schema),
                oracle_quote(&index.name)
            ));
            dropped_indexes.push(index.name.clone());
        }
    }
    let key_before: Vec<Option<String>> = before
        .primary_key
        .iter()
        .map(|k| renamed(k).map(oracle_name))
        .collect();
    let key_after: Vec<String> = after.primary_key.iter().filter_map(final_of).collect();
    let key_changed = key_before.iter().any(Option::is_none)
        || key_before.into_iter().flatten().collect::<Vec<_>>() != key_after;
    if key_changed {
        if let Some(name) = &before.primary_key_name {
            statements.push(alter(format!("DROP CONSTRAINT {}", oracle_quote(name))));
        }
    }
    for name in &dropped {
        statements.push(alter(format!("DROP COLUMN {}", oracle_quote(name))));
        warnings.push(format!(
            "Dropping {name} loses its values: Undo brings the column back empty."
        ));
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let new = oracle_name(column);
        if &new != original {
            statements.push(alter(format!(
                "RENAME COLUMN {} TO {}",
                oracle_quote(original),
                oracle_quote(&new)
            )));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let old = find_before(original).expect("checked above");
        if old.computed.is_some() || old.identity.is_some() {
            continue;
        }
        let named = oracle_quote(&oracle_name(column));
        if same_type(&old.data_type) != same_type(&column.data_type) {
            statements.push(alter(format!(
                "MODIFY ({named} {})",
                column.data_type.trim()
            )));
            warnings.push(format!(
                "{} changes from {} to {}: Oracle refuses it if a value does not fit.",
                column.name,
                old.data_type,
                column.data_type.trim()
            ));
        }
        if old.default.as_deref().map(str::trim) != column.default.as_deref().map(str::trim) {
            statements.push(alter(format!(
                "MODIFY ({named} DEFAULT {})",
                column.default.as_deref().map_or("NULL", str::trim)
            )));
        }
        if old.nullable != column.nullable {
            statements.push(alter(format!(
                "MODIFY ({named} {})",
                if column.nullable { "NULL" } else { "NOT NULL" }
            )));
            if !column.nullable {
                warnings.push(format!(
                    "{} will not allow nulls: Oracle refuses it if a row has one.",
                    column.name
                ));
            }
        }
    }
    for column in after.columns.iter().filter(|c| c.original.is_none()) {
        let named = oracle_quote(&oracle_name(column));
        if let Some(computed) = &column.computed {
            statements.push(alter(format!("ADD ({named} AS ({}))", computed.trim())));
            continue;
        }
        let mut add = format!("ADD ({named} {}", oracle_type(column));
        if let Some(default) = &column.default {
            add.push_str(&format!(" DEFAULT {}", default.trim()));
        }
        if !column.nullable && column.identity.is_none() {
            add.push_str(" NOT NULL");
            if column.default.is_none() {
                warnings.push(format!(
                    "{} does not allow nulls and has no default: if the table has rows, Oracle refuses it.",
                    column.name
                ));
            }
        }
        add.push(')');
        statements.push(alter(add));
    }
    if key_changed && !key_after.is_empty() {
        let name = before
            .primary_key_name
            .clone()
            .unwrap_or_else(|| constraint_name("PK", &place.name, "").to_uppercase());
        statements.push(alter(format!(
            "ADD CONSTRAINT {} PRIMARY KEY ({})",
            oracle_quote(&name),
            key_after
                .iter()
                .map(|k| oracle_quote(k))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    for index in &wanted {
        let there = before.indexes.iter().any(|b| b.name == index.name);
        if !there || dropped_indexes.contains(&index.name) {
            statements.push(oracle_index(place, index));
        }
    }
    if statements.is_empty() {
        return Err("Nothing has changed.".into());
    }
    Ok(Plan {
        statements,
        warnings,
        summary: format!(
            "Changes {}.{}. The table as it was is kept so that Undo can change it back.",
            place.schema, place.name
        ),
    })
}

/// The name a column is given in PostgreSQL: one written as an unquoted name would be (letters,
/// digits, _ and $) is in small letters, as PostgreSQL keeps those; a name already in the table is
/// kept as it is.
pub fn postgres_name(column: &TableColumn) -> String {
    let simple = column
        .name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && column
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_$".contains(c));
    if column.original.as_deref() == Some(column.name.as_str()) || !simple {
        column.name.clone()
    } else {
        column.name.to_lowercase()
    }
}

fn postgres_add(column: &TableColumn) -> String {
    let named = oracle_quote(&postgres_name(column));
    if let Some(computed) = &column.computed {
        return format!(
            "{named} {} GENERATED ALWAYS AS ({}) STORED",
            column.data_type.trim(),
            computed.trim()
        );
    }
    let mut add = format!("{named} {}", column.data_type.trim());
    if let Some(generated) = &column.identity {
        add.push_str(&format!(" GENERATED {} AS IDENTITY", generated.trim()));
    } else if let Some(default) = &column.default {
        add.push_str(&format!(" DEFAULT {}", default.trim()));
    }
    if !column.nullable && column.identity.is_none() {
        add.push_str(" NOT NULL");
    }
    add
}

/// PostgreSQL's table change, in one transaction. An index on a column that is dropped goes with
/// it, as PostgreSQL drops it; one wanted that is not there is made from its own definition.
fn plan_postgres_table(place: &Place, before: &TableDesign, after: &TableDesign) -> Result<Plan> {
    let table = format!(
        "{}.{}",
        oracle_quote(&place.schema),
        oracle_quote(&place.name)
    );
    let alter = |rest: String| format!("ALTER TABLE {table} {rest}");
    let renamed = |old: &str| -> Option<&TableColumn> {
        after
            .columns
            .iter()
            .find(|c| c.original.as_deref() == Some(old))
    };
    let final_of = |name: &String| -> Option<String> {
        after
            .columns
            .iter()
            .find(|c| &c.name == name)
            .or_else(|| renamed(name))
            .map(postgres_name)
    };
    let find_before = |name: &str| before.columns.iter().find(|c| c.name == name);
    let mut statements = Vec::new();
    let mut warnings = Vec::new();
    let dropped: Vec<&str> = before
        .columns
        .iter()
        .filter(|c| renamed(&c.name).is_none())
        .map(|c| c.name.as_str())
        .collect();
    let key_before: Vec<Option<String>> = before
        .primary_key
        .iter()
        .map(|k| renamed(k).map(postgres_name))
        .collect();
    let key_after: Vec<String> = after.primary_key.iter().filter_map(final_of).collect();
    let key_changed = key_before.iter().any(Option::is_none)
        || key_before.into_iter().flatten().collect::<Vec<_>>() != key_after;
    if key_changed {
        if let Some(name) = &before.primary_key_name {
            statements.push(alter(format!("DROP CONSTRAINT {}", oracle_quote(name))));
        }
    }
    for name in &dropped {
        statements.push(alter(format!("DROP COLUMN {}", oracle_quote(name))));
        warnings.push(format!(
            "Dropping {name} loses its values: Undo brings the column back empty."
        ));
        for index in before.indexes.iter().filter(|i| i.uses(name)) {
            warnings.push(format!(
                "The index {} uses {name}, so PostgreSQL drops it too; Undo makes it again.",
                index.name
            ));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let new = postgres_name(column);
        if &new != original {
            statements.push(alter(format!(
                "RENAME COLUMN {} TO {}",
                oracle_quote(original),
                oracle_quote(&new)
            )));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let old = find_before(original).expect("checked above");
        if old.computed.is_some() || old.identity.is_some() {
            continue;
        }
        let named = oracle_quote(&postgres_name(column));
        let new_type = column.data_type.trim();
        if same_type(&old.data_type) != same_type(&column.data_type) {
            statements.push(alter(format!(
                "ALTER COLUMN {named} TYPE {new_type} USING {named}::{new_type}"
            )));
            warnings.push(format!(
                "{} changes from {} to {new_type}: PostgreSQL refuses it if a value does not convert, and nothing is kept.",
                column.name, old.data_type
            ));
        }
        if old.default.as_deref().map(str::trim) != column.default.as_deref().map(str::trim) {
            statements.push(alter(match &column.default {
                Some(default) => format!("ALTER COLUMN {named} SET DEFAULT {}", default.trim()),
                None => format!("ALTER COLUMN {named} DROP DEFAULT"),
            }));
        }
        if old.nullable != column.nullable {
            statements.push(alter(format!(
                "ALTER COLUMN {named} {} NOT NULL",
                if column.nullable { "DROP" } else { "SET" }
            )));
            if !column.nullable {
                warnings.push(format!(
                    "{} will not allow nulls: PostgreSQL refuses it if a row has one, and nothing is kept.",
                    column.name
                ));
            }
        }
    }
    for column in after.columns.iter().filter(|c| c.original.is_none()) {
        statements.push(alter(format!("ADD COLUMN {}", postgres_add(column))));
        if !column.nullable
            && column.default.is_none()
            && column.identity.is_none()
            && column.computed.is_none()
        {
            warnings.push(format!(
                "{} does not allow nulls and has no default: if the table has rows, PostgreSQL refuses it.",
                column.name
            ));
        }
    }
    if key_changed && !key_after.is_empty() {
        let name = before
            .primary_key_name
            .clone()
            .unwrap_or_else(|| format!("{}_pkey", place.name));
        statements.push(alter(format!(
            "ADD CONSTRAINT {} PRIMARY KEY ({})",
            oracle_quote(&name),
            key_after
                .iter()
                .map(|k| oracle_quote(k))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    for index in &after.indexes {
        let there = before.indexes.iter().any(|b| b.name == index.name);
        let gone = before
            .indexes
            .iter()
            .any(|b| b.name == index.name && dropped.iter().any(|d| b.uses(d)));
        if there && !gone {
            continue;
        }
        if index.keys.iter().any(|(k, _)| final_of(k).is_none()) {
            continue;
        }
        statements.push(match &index.definition {
            Some(definition) => definition.clone(),
            None => format!(
                "CREATE {}INDEX {} ON {table} ({})",
                if index.unique { "UNIQUE " } else { "" },
                oracle_quote(&index.name),
                index
                    .keys
                    .iter()
                    .filter_map(|(k, _)| final_of(k))
                    .map(|k| oracle_quote(&k))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    if statements.is_empty() {
        return Err("Nothing has changed.".into());
    }
    Ok(Plan {
        statements,
        warnings,
        summary: format!(
            "Changes {}.{} in one transaction, kept only if every statement succeeds. The table as it was is kept so that Undo can change it back.",
            place.schema, place.name
        ),
    })
}

/// The statement that would make a PostgreSQL table as described, then `extras`.
pub fn postgres_table_script(place: &Place, design: &TableDesign, extras: &[String]) -> String {
    let mut lines: Vec<String> = design
        .columns
        .iter()
        .map(|c| format!("    {}", postgres_add(c)))
        .collect();
    if !design.primary_key.is_empty() {
        let constraint = design
            .primary_key_name
            .as_deref()
            .map(|n| format!("CONSTRAINT {} ", oracle_quote(n)))
            .unwrap_or_default();
        lines.push(format!(
            "    {constraint}PRIMARY KEY ({})",
            design
                .primary_key
                .iter()
                .map(|k| oracle_quote(k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut script = format!(
        "CREATE TABLE {}.{} (\n{}\n);\n",
        oracle_quote(&place.schema),
        oracle_quote(&place.name),
        lines.join(",\n")
    );
    for index in &design.indexes {
        if let Some(definition) = &index.definition {
            script.push_str(definition);
            script.push_str(";\n");
        }
    }
    for extra in extras {
        script.push_str(extra);
        script.push('\n');
    }
    script
}

/// A type as MariaDB and MySQL write it, such as varchar(40), int(11) unsigned or enum('a','b'):
/// quotes that close, brackets that balance, and nothing that could end the statement.
fn valid_mysql_type(t: &str) -> bool {
    let t = t.trim();
    if t.is_empty() || t.len() > 400 || !t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let (mut depth, mut quoted) = (0i32, false);
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    quoted = false;
                }
            }
            continue;
        }
        match c {
            '\'' => quoted = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            c if c.is_ascii_alphanumeric() || " _,".contains(c) => {}
            _ => return false,
        }
    }
    depth == 0 && !quoted
}

/// A column as MariaDB and MySQL write it in CHANGE and ADD: type, nulls, default.
fn mysql_column(column: &TableColumn, name: &str) -> String {
    if let Some(computed) = &column.computed {
        return format!(
            "{} {} GENERATED ALWAYS AS ({}) VIRTUAL",
            backtick(name),
            column.data_type.trim(),
            computed.trim()
        );
    }
    let mut line = format!(
        "{} {} {}",
        backtick(name),
        column.data_type.trim(),
        if column.nullable { "NULL" } else { "NOT NULL" }
    );
    if let Some(default) = &column.default {
        line.push_str(&format!(" DEFAULT {}", default.trim()));
    }
    if column.identity.is_some() {
        line.push_str(" AUTO_INCREMENT");
    }
    line
}

/// MariaDB's and MySQL's table change: one ALTER TABLE, which they run whole or not at all.
fn plan_mysql_table(place: &Place, before: &TableDesign, after: &TableDesign) -> Result<Plan> {
    let renamed = |old: &str| -> Option<&TableColumn> {
        after
            .columns
            .iter()
            .find(|c| c.original.as_deref() == Some(old))
    };
    let final_of = |name: &String| -> Option<String> {
        after
            .columns
            .iter()
            .find(|c| &c.name == name)
            .or_else(|| renamed(name))
            .map(|c| c.name.clone())
    };
    let find_before = |name: &str| before.columns.iter().find(|c| c.name == name);
    let mut clauses = Vec::new();
    let mut warnings = Vec::new();
    let dropped: Vec<&str> = before
        .columns
        .iter()
        .filter(|c| renamed(&c.name).is_none())
        .map(|c| c.name.as_str())
        .collect();
    let key_before: Vec<Option<String>> = before
        .primary_key
        .iter()
        .map(|k| renamed(k).map(|c| c.name.clone()))
        .collect();
    let key_after: Vec<String> = after.primary_key.iter().filter_map(final_of).collect();
    let key_changed = key_before.iter().any(Option::is_none)
        || key_before.into_iter().flatten().collect::<Vec<_>>() != key_after;
    if key_changed && !before.primary_key.is_empty() {
        clauses.push("DROP PRIMARY KEY".to_string());
    }
    for name in &dropped {
        clauses.push(format!("DROP COLUMN {}", backtick(name)));
        warnings.push(format!(
            "Dropping {name} loses its values: Undo brings the column back empty."
        ));
        for index in before.indexes.iter().filter(|i| i.uses(name)) {
            warnings.push(format!(
                "The index {} uses {name}: the server takes the column out of it, or drops it; Undo makes it again.",
                index.name
            ));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let old = find_before(original).expect("checked above");
        if old.computed.is_some() || old.identity.is_some() {
            if &column.name != original {
                clauses.push(format!(
                    "RENAME COLUMN {} TO {}",
                    backtick(original),
                    backtick(&column.name)
                ));
            }
            continue;
        }
        let changed = &column.name != original
            || same_type(&old.data_type) != same_type(&column.data_type)
            || old.nullable != column.nullable
            || old.default.as_deref().map(str::trim) != column.default.as_deref().map(str::trim);
        if changed {
            clauses.push(format!(
                "CHANGE COLUMN {} {}",
                backtick(original),
                mysql_column(column, &column.name)
            ));
            if same_type(&old.data_type) != same_type(&column.data_type) {
                warnings.push(format!(
                    "{} changes from {} to {}: the server refuses it if a value does not fit, and nothing is changed.",
                    column.name,
                    old.data_type,
                    column.data_type.trim()
                ));
            }
            if old.nullable && !column.nullable {
                warnings.push(format!(
                    "{} will not allow nulls: the server refuses it if a row has one.",
                    column.name
                ));
            }
        }
    }
    for column in after.columns.iter().filter(|c| c.original.is_none()) {
        clauses.push(format!("ADD COLUMN {}", mysql_column(column, &column.name)));
    }
    if key_changed && !key_after.is_empty() {
        clauses.push(format!(
            "ADD PRIMARY KEY ({})",
            key_after
                .iter()
                .map(|k| backtick(k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for index in &after.indexes {
        let there = before.indexes.iter().any(|b| b.name == index.name);
        if there || index.keys.iter().any(|(k, _)| final_of(k).is_none()) {
            continue;
        }
        clauses.push(format!(
            "ADD {}INDEX {} ({})",
            if index.unique { "UNIQUE " } else { "" },
            backtick(&index.name),
            index
                .keys
                .iter()
                .filter_map(|(k, _)| final_of(k))
                .map(|k| backtick(&k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if clauses.is_empty() {
        return Err("Nothing has changed.".into());
    }
    Ok(Plan {
        statements: vec![format!(
            "ALTER TABLE {}.{}\n  {}",
            backtick(&place.database),
            backtick(&place.name),
            clauses.join(",\n  ")
        )],
        warnings,
        summary: format!(
            "Changes {}.{} in one ALTER TABLE, which the server runs whole or not at all. The table as it was is kept so that Undo can change it back.",
            place.database, place.name
        ),
    })
}

/// The table SQLite's change makes before it takes the old one's name.
pub const SQLITE_NEW: &str = "linxterm_new_";

/// SQLite's table change: the table made again, as SQLite documents, in one transaction. The
/// rows are copied by column, the old table dropped, the new one given its name, and its indexes
/// and triggers made again.
fn plan_sqlite_table(place: &Place, before: &TableDesign, after: &TableDesign) -> Result<Plan> {
    let db = sqlite_quote(&place.database);
    let new = format!("{SQLITE_NEW}{}", place.name);
    let renamed = |old: &str| -> Option<&TableColumn> {
        after
            .columns
            .iter()
            .find(|c| c.original.as_deref() == Some(old))
    };
    let final_of = |name: &String| -> Option<String> {
        after
            .columns
            .iter()
            .find(|c| &c.name == name)
            .or_else(|| renamed(name))
            .map(|c| c.name.clone())
    };
    let changed = after.columns.len() != before.columns.len()
        || after.primary_key != before.primary_key
        || after.columns.iter().zip(&before.columns).any(|(a, b)| {
            a.original.as_deref() != Some(b.name.as_str())
                || a.name != b.name
                || same_type(&a.data_type) != same_type(&b.data_type)
                || a.nullable != b.nullable
                || a.default.as_deref().map(str::trim) != b.default.as_deref().map(str::trim)
        });
    if !changed {
        return Err("Nothing has changed.".into());
    }
    let mut warnings = Vec::new();
    let auto = after.primary_key.len() == 1
        && after
            .columns
            .iter()
            .any(|c| c.identity.is_some() && after.primary_key[0] == c.name);
    let mut lines: Vec<String> = after
        .columns
        .iter()
        .map(|c| {
            let mut line = sqlite_quote(&c.name);
            if !c.data_type.trim().is_empty() {
                line.push(' ');
                line.push_str(c.data_type.trim());
            }
            if auto && after.primary_key[0] == c.name {
                line.push_str(" PRIMARY KEY AUTOINCREMENT");
            }
            if !c.nullable {
                line.push_str(" NOT NULL");
            }
            if let Some(default) = &c.default {
                line.push_str(&format!(" DEFAULT {}", default.trim()));
            }
            line
        })
        .collect();
    if !after.primary_key.is_empty() && !auto {
        lines.push(format!(
            "PRIMARY KEY ({})",
            after
                .primary_key
                .iter()
                .map(|k| sqlite_quote(k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut statements = vec![format!(
        "CREATE TABLE {db}.{} (\n    {}\n)",
        sqlite_quote(&new),
        lines.join(",\n    ")
    )];
    let kept: Vec<&TableColumn> = after
        .columns
        .iter()
        .filter(|c| c.original.is_some())
        .collect();
    if !kept.is_empty() {
        statements.push(format!(
            "INSERT INTO {db}.{} ({}) SELECT {} FROM {db}.{}",
            sqlite_quote(&new),
            kept.iter()
                .map(|c| sqlite_quote(&c.name))
                .collect::<Vec<_>>()
                .join(", "),
            kept.iter()
                .map(|c| sqlite_quote(c.original.as_deref().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(", "),
            sqlite_quote(&place.name)
        ));
    }
    for old in &before.columns {
        if renamed(&old.name).is_none() {
            warnings.push(format!(
                "Dropping {} loses its values: Undo brings the column back empty.",
                old.name
            ));
        }
    }
    statements.push(format!("DROP TABLE {db}.{}", sqlite_quote(&place.name)));
    statements.push(format!(
        "ALTER TABLE {db}.{} RENAME TO {}",
        sqlite_quote(&new),
        sqlite_quote(&place.name)
    ));
    for index in &after.indexes {
        let keys: Option<Vec<String>> = index.keys.iter().map(|(k, _)| final_of(k)).collect();
        let Some(keys) = keys else {
            warnings.push(format!(
                "The index {} uses a column that is dropped, so it is not made again.",
                index.name
            ));
            continue;
        };
        let untouched = index.keys.iter().zip(&keys).all(|((k, _), f)| k == f)
            && before
                .indexes
                .iter()
                .any(|b| b.name == index.name && b.keys == index.keys);
        statements.push(match (&index.definition, untouched) {
            (Some(definition), true) => definition.clone(),
            _ => format!(
                "CREATE {}INDEX {db}.{} ON {} ({})",
                if index.unique { "UNIQUE " } else { "" },
                sqlite_quote(&index.name),
                sqlite_quote(&place.name),
                keys.iter()
                    .map(|k| sqlite_quote(k))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    statements.extend(after.triggers.iter().cloned());
    Ok(Plan {
        statements,
        warnings,
        summary: format!(
            "Changes {} by making it again, in one transaction kept only if every statement succeeds and its foreign keys still hold. The table as it was is kept so that Undo can change it back.",
            place.name
        ),
    })
}

/// The statement that makes an index in Oracle.
pub fn oracle_index(place: &Place, index: &TableIndex) -> String {
    format!(
        "CREATE {}INDEX {}.{} ON {}.{} ({})",
        if index.unique { "UNIQUE " } else { "" },
        oracle_quote(&place.schema),
        oracle_quote(&index.name),
        oracle_quote(&place.schema),
        oracle_quote(&place.name),
        index
            .keys
            .iter()
            .map(|(k, desc)| format!("{}{}", oracle_quote(k), if *desc { " DESC" } else { "" }))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// An expression for a default: brackets that balance, and no statement after it.
fn valid_expression(e: &str) -> std::result::Result<(), String> {
    let e = e.trim();
    if e.is_empty() || e.len() > 4000 {
        return Err("A default is an expression of up to 4000 characters.".into());
    }
    let mut depth = 0i32;
    let mut chars = e.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => loop {
                match chars.next() {
                    Some('\'') if chars.peek() == Some(&'\'') => {
                        chars.next();
                    }
                    Some('\'') => break,
                    Some(_) => {}
                    None => return Err("A default has a string that is not closed.".into()),
                }
            },
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err("A default's brackets do not balance.".into());
                }
            }
            ';' => return Err("A default is one expression, without ;.".into()),
            '-' if chars.peek() == Some(&'-') => return Err("A default has no comments.".into()),
            '/' if chars.peek() == Some(&'*') => return Err("A default has no comments.".into()),
            _ => {}
        }
    }
    if depth != 0 {
        return Err("A default's brackets do not balance.".into());
    }
    Ok(())
}

fn valid_name(name: &str) -> std::result::Result<(), String> {
    if name.trim().is_empty() {
        return Err("Every column needs a name.".into());
    }
    if name.chars().count() > MOST_NAME || name.chars().any(char::is_control) {
        return Err(format!(
            "A column's name is up to {MOST_NAME} characters, without control characters."
        ));
    }
    Ok(())
}

fn constraint_name(prefix: &str, table: &str, column: &str) -> String {
    let name = if column.is_empty() {
        format!("{prefix}_{table}")
    } else {
        format!("{prefix}_{table}_{column}")
    };
    name.chars().take(MOST_NAME).collect()
}

fn column_type(c: &TableColumn) -> String {
    match &c.identity {
        Some(identity) => format!("{} IDENTITY({identity})", c.data_type.trim()),
        None => c.data_type.trim().to_string(),
    }
}

/// Plans changing a table from `before` (as the server has it) to `after` (as the designer has it).
pub fn plan_table(
    engine: &str,
    place: &Place,
    before: &TableDesign,
    after: &TableDesign,
) -> Result<Plan> {
    if !designs_tables(engine) {
        return Err(match engine {
            "sqlite" => "Changing a SQLite table's columns is not there yet: SQLite needs the table made again for most of it.".into(),
            _ => not_yet(engine),
        });
    }
    if after.columns.is_empty() {
        return Err("A table keeps at least one column.".into());
    }
    if after.columns.len() > MOST_COLUMNS {
        return Err(format!("A table has up to {MOST_COLUMNS} columns here."));
    }
    let find_before = |name: &str| before.columns.iter().find(|c| c.name == name);
    let mut seen: Vec<String> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    for column in &after.columns {
        valid_name(&column.name)?;
        let lower = column.name.to_lowercase();
        if seen.contains(&lower) {
            return Err(format!("Two columns are named {}.", column.name));
        }
        seen.push(lower);
        if let Some(original) = &column.original {
            let old = find_before(original)
                .ok_or_else(|| format!("{original} is no longer in the table: open it again."))?;
            if kept.contains(original) {
                return Err(format!("{original} appears twice."));
            }
            kept.push(original.clone());
            if (old.identity.is_some() || old.computed.is_some())
                && (old.identity != column.identity
                    || old.computed != column.computed
                    || (old.computed.is_none()
                        && same_type(&old.data_type) != same_type(&column.data_type)))
            {
                return Err(format!(
                    "{} is an identity or computed column: it can be renamed or dropped here, not changed.",
                    original
                ));
            }
        } else if column.identity.is_some() && column.computed.is_some() {
            return Err("A column is computed or an identity, not both.".into());
        }
        if column.computed.is_none() && engine == "oracle" && !valid_oracle_type(&column.data_type)
        {
            return Err(format!(
                "{}'s type is not one Oracle writes, such as NUMBER(10,2), VARCHAR2(40 CHAR) or DATE.",
                column.name
            ));
        }
        if column.computed.is_none()
            && engine == "postgresql"
            && !valid_oracle_type(&column.data_type.replace(['[', ']'], ""))
        {
            return Err(format!(
                "{}'s type is not one PostgreSQL writes, such as integer, character varying(40) or numeric(10,2).",
                column.name
            ));
        }
        if column.computed.is_none() && engine == "mysql" && !valid_mysql_type(&column.data_type) {
            return Err(format!(
                "{}'s type is not one MariaDB or MySQL writes, such as int, varchar(40) or decimal(10,2).",
                column.name
            ));
        }
        if column.computed.is_none()
            && engine == "sqlite"
            && !(column.data_type.trim().is_empty() || valid_oracle_type(&column.data_type))
        {
            return Err(format!(
                "{}'s type is not one SQLite takes, such as INTEGER, TEXT, REAL or VARCHAR(40); it may be left empty.",
                column.name
            ));
        }
        if column.computed.is_none() && engine == "sqlserver" && !valid_type(&column.data_type) {
            return Err(format!(
                "{}'s type is not one SQL Server writes, such as int, nvarchar(40) or decimal(10,2).",
                column.name
            ));
        }
        if let Some(default) = &column.default {
            valid_expression(default).map_err(|e| format!("{}: {e}", column.name))?;
            if column.identity.is_some() || column.computed.is_some() {
                return Err(format!(
                    "{} is an identity or computed column, which has no default.",
                    column.name
                ));
            }
        }
        if let Some(computed) = &column.computed {
            valid_expression(computed).map_err(|e| format!("{}: {e}", column.name))?;
        }
    }
    let after_named = |name: &str| after.columns.iter().find(|c| c.name == name);
    for key in &after.primary_key {
        let column = after_named(key)
            .ok_or_else(|| format!("The primary key names {key}, which is not a column."))?;
        if column.nullable && column.computed.is_none() {
            return Err(format!(
                "{key} is in the primary key, so it cannot allow nulls."
            ));
        }
    }
    if after
        .primary_key
        .iter()
        .map(|k| k.to_lowercase())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != after.primary_key.len()
    {
        return Err("The primary key names a column twice.".into());
    }
    if engine == "oracle" {
        return plan_oracle_table(place, before, after);
    }
    if engine == "postgresql" {
        return plan_postgres_table(place, before, after);
    }
    if engine == "mysql" {
        return plan_mysql_table(place, before, after);
    }
    if engine == "sqlite" {
        return plan_sqlite_table(place, before, after);
    }
    let table = format!(
        "{}.{}.{}",
        bracket(&place.database),
        bracket(&place.schema),
        bracket(&place.name)
    );
    let alter = |rest: String| format!("ALTER TABLE {table} {rest}");
    // Where each column of the table before goes: its name after, or none when dropped.
    let renamed = |old: &str| -> Option<&TableColumn> {
        after
            .columns
            .iter()
            .find(|c| c.original.as_deref() == Some(old))
    };
    let mut statements = Vec::new();
    let mut warnings = Vec::new();
    // The columns of the table before that are dropped or change type or nulls: SQL Server keeps
    // an index or key that uses one from changing, so those are dropped first and made again.
    let changed: Vec<&str> = before
        .columns
        .iter()
        .filter(|old| match renamed(&old.name) {
            None => true,
            Some(new) => {
                old.computed.is_none()
                    && (same_type(&old.data_type) != same_type(&new.data_type)
                        || old.nullable != new.nullable)
            }
        })
        .map(|c| c.name.as_str())
        .collect();
    // The indexes wanted after, named as the table is named after: a column named as before is
    // followed to its new name, and an index on a column dropped goes with it.
    let mut wanted: Vec<TableIndex> = Vec::new();
    for index in &after.indexes {
        let follow = |name: &String| -> Option<String> {
            if after.columns.iter().any(|c| &c.name == name) {
                return Some(name.clone());
            }
            renamed(name).map(|c| c.name.clone())
        };
        let keys: Option<Vec<(String, bool)>> = index
            .keys
            .iter()
            .map(|(k, desc)| follow(k).map(|k| (k, *desc)))
            .collect();
        let included: Option<Vec<String>> = index.included.iter().map(follow).collect();
        match (keys, included) {
            (Some(keys), Some(included)) => wanted.push(TableIndex {
                keys,
                included,
                ..index.clone()
            }),
            _ => warnings.push(format!(
                "The index {} uses a column that is dropped, so it is dropped too.",
                index.name
            )),
        }
    }
    let as_after = |index: &TableIndex| -> Option<TableIndex> {
        let keys: Option<Vec<(String, bool)>> = index
            .keys
            .iter()
            .map(|(k, desc)| renamed(k).map(|c| (c.name.clone(), *desc)))
            .collect();
        let included: Option<Vec<String>> = index
            .included
            .iter()
            .map(|c| renamed(c).map(|c| c.name.clone()))
            .collect();
        Some(TableIndex {
            keys: keys?,
            included: included?,
            ..index.clone()
        })
    };
    let mut dropped_indexes: Vec<String> = Vec::new();
    for index in &before.indexes {
        let kept = !changed.iter().any(|c| index.uses(c))
            && as_after(index).is_some_and(|mine| wanted.contains(&mine));
        if !kept {
            statements.push(format!("DROP INDEX {} ON {table}", bracket(&index.name)));
            dropped_indexes.push(index.name.clone());
        }
    }
    let key_before: Vec<Option<String>> = before
        .primary_key
        .iter()
        .map(|k| renamed(k).map(|c| c.name.clone()))
        .collect();
    let key_changed = key_before.iter().any(Option::is_none)
        || key_before.into_iter().flatten().collect::<Vec<_>>() != after.primary_key
        || before
            .primary_key
            .iter()
            .any(|k| changed.contains(&k.as_str()));
    if key_changed {
        if let Some(name) = &before.primary_key_name {
            statements.push(alter(format!("DROP CONSTRAINT {}", bracket(name))));
        }
    }
    for old in &before.columns {
        if renamed(&old.name).is_none() {
            if let Some(default) = &old.default_name {
                statements.push(alter(format!("DROP CONSTRAINT {}", bracket(default))));
            }
            statements.push(alter(format!("DROP COLUMN {}", bracket(&old.name))));
            warnings.push(format!(
                "Dropping {} loses its values: Undo brings the column back empty.",
                old.name
            ));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        if &column.name != original {
            statements.push(format!(
                "EXEC {}.sys.sp_rename {}, {}, N'COLUMN'",
                bracket(&place.database),
                n_string(&format!(
                    "{}.{}.{}",
                    bracket(&place.schema),
                    bracket(&place.name),
                    bracket(original)
                )),
                n_string(&column.name)
            ));
        }
    }
    for column in &after.columns {
        let Some(original) = &column.original else {
            continue;
        };
        let old = find_before(original).expect("checked above");
        if old.computed.is_some() {
            continue;
        }
        let type_changed = same_type(&old.data_type) != same_type(&column.data_type)
            || old.nullable != column.nullable;
        let default_changed =
            old.default.as_deref().map(str::trim) != column.default.as_deref().map(str::trim);
        let named = bracket(&column.name);
        if (type_changed || default_changed) && old.default_name.is_some() {
            statements.push(alter(format!(
                "DROP CONSTRAINT {}",
                bracket(old.default_name.as_deref().unwrap_or_default())
            )));
        }
        if type_changed {
            statements.push(alter(format!(
                "ALTER COLUMN {named} {} {}",
                column.data_type.trim(),
                if column.nullable { "NULL" } else { "NOT NULL" }
            )));
            if !column.nullable && old.nullable {
                warnings.push(format!(
                    "{} will not allow nulls: saving fails if a row has one.",
                    column.name
                ));
            }
            if same_type(&old.data_type) != same_type(&column.data_type) {
                warnings.push(format!(
                    "{} changes from {} to {}: saving fails if a value does not fit, and nothing is kept.",
                    column.name,
                    old.data_type,
                    column.data_type.trim()
                ));
            }
        }
        let had_default = old.default_name.is_some() || old.default.is_some();
        if let Some(default) = &column.default {
            if default_changed || (type_changed && had_default) {
                statements.push(alter(format!(
                    "ADD CONSTRAINT {} DEFAULT ({}) FOR {named}",
                    bracket(&constraint_name("DF", &place.name, &column.name)),
                    default.trim()
                )));
            }
        }
    }
    for column in after.columns.iter().filter(|c| c.original.is_none()) {
        let named = bracket(&column.name);
        if let Some(computed) = &column.computed {
            statements.push(alter(format!("ADD {named} AS {}", computed.trim())));
            continue;
        }
        let mut add = format!(
            "ADD {named} {} {}",
            column_type(column),
            if column.nullable { "NULL" } else { "NOT NULL" }
        );
        if let Some(default) = &column.default {
            add.push_str(&format!(
                " CONSTRAINT {} DEFAULT ({})",
                bracket(&constraint_name("DF", &place.name, &column.name)),
                default.trim()
            ));
        } else if !column.nullable && column.identity.is_none() {
            warnings.push(format!(
                "{} does not allow nulls and has no default: if the table has rows, saving fails.",
                column.name
            ));
        }
        statements.push(alter(add));
    }
    if key_changed && !after.primary_key.is_empty() {
        let name = before
            .primary_key_name
            .clone()
            .unwrap_or_else(|| constraint_name("PK", &place.name, ""));
        let kind = match before.primary_key_kind.to_ascii_uppercase().as_str() {
            "NONCLUSTERED" => " NONCLUSTERED",
            "CLUSTERED" => " CLUSTERED",
            _ => "",
        };
        statements.push(alter(format!(
            "ADD CONSTRAINT {} PRIMARY KEY{kind} ({})",
            bracket(&name),
            after
                .primary_key
                .iter()
                .map(|k| bracket(k))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let two_part = format!("{}.{}", bracket(&place.schema), bracket(&place.name));
    for index in &wanted {
        let there = before.indexes.iter().any(|b| b.name == index.name);
        if !there || dropped_indexes.contains(&index.name) {
            statements.push(index.statement(&format!("{}.{two_part}", bracket(&place.database))));
        }
    }
    if statements.is_empty() {
        return Err("Nothing has changed.".into());
    }
    Ok(Plan {
        statements,
        warnings,
        summary: format!(
            "Changes {}.{} in {}, in a transaction kept only if every statement succeeds. The table as it was is kept so that Undo can change it back.",
            bracket(&place.schema),
            bracket(&place.name),
            bracket(&place.database)
        ),
    })
}

/// The design Undo goes back to, named as the table is named now.
pub fn undo_target(change: &Change) -> Option<TableDesign> {
    let before = change.before_table.as_ref()?;
    let now = change.after_table.as_ref()?;
    let mut target = before.clone();
    for column in &mut target.columns {
        let there = |name: &String| now.columns.iter().any(|c| &c.name == name);
        // Where the change ran only part way (Oracle), a column it did not rename keeps its old name.
        let current = change
            .renames
            .iter()
            .find(|(old, _)| *old == column.name)
            .map(|(_, new)| new.clone())
            .filter(there)
            .or_else(|| Some(column.name.clone()).filter(there));
        column.original = current;
        // A default made again gets a name of LinXTerm's.
        column.default_name = None;
    }
    Some(target)
}

/// The columns kept by a change: their name before, and after (as the engine names it).
pub fn renames_of(engine: &str, after: &TableDesign) -> Vec<(String, String)> {
    after
        .columns
        .iter()
        .filter_map(|c| {
            c.original.clone().map(|o| {
                (
                    o,
                    match engine {
                        "oracle" => oracle_name(c),
                        "postgresql" => postgres_name(c),
                        _ => c.name.clone(),
                    },
                )
            })
        })
        .collect()
}

/// The statement that would make a SQL Server table as described: its columns, defaults and
/// primary key, then `extras` (its other constraints and indexes, already written).
pub fn sqlserver_table_script(place: &Place, design: &TableDesign, extras: &[String]) -> String {
    let mut lines: Vec<String> = design
        .columns
        .iter()
        .map(|c| {
            if let Some(computed) = &c.computed {
                return format!("    {} AS {}", bracket(&c.name), computed.trim());
            }
            let mut line = format!(
                "    {} {} {}",
                bracket(&c.name),
                column_type(c),
                if c.nullable { "NULL" } else { "NOT NULL" }
            );
            if let Some(default) = &c.default {
                match &c.default_name {
                    Some(name) => line.push_str(&format!(
                        " CONSTRAINT {} DEFAULT {}",
                        bracket(name),
                        default.trim()
                    )),
                    None => line.push_str(&format!(" DEFAULT {}", default.trim())),
                }
            }
            line
        })
        .collect();
    if !design.primary_key.is_empty() {
        let kind = if design.primary_key_kind.is_empty() {
            String::new()
        } else {
            format!(" {}", design.primary_key_kind.to_ascii_uppercase())
        };
        let constraint = design
            .primary_key_name
            .as_deref()
            .map(|n| format!("CONSTRAINT {} ", bracket(n)))
            .unwrap_or_default();
        lines.push(format!(
            "    {constraint}PRIMARY KEY{kind} ({})",
            design
                .primary_key
                .iter()
                .map(|k| bracket(k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut script = format!(
        "-- {}.{}.{}, as SQL Server describes it. Run in that database.\nCREATE TABLE {}.{} (\n{}\n);\n",
        bracket(&place.database),
        bracket(&place.schema),
        bracket(&place.name),
        bracket(&place.schema),
        bracket(&place.name),
        lines.join(",\n")
    );
    let table = format!("{}.{}", bracket(&place.schema), bracket(&place.name));
    for index in &design.indexes {
        script.push_str(&index.statement(&table));
        script.push_str(
            ";
",
        );
    }
    for extra in extras {
        script.push_str(extra);
        script.push('\n');
    }
    script
}
