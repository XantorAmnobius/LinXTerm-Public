//! SQLite files on this computer, through the SQLite LinXTerm carries. A file that does not exist is
//! not made: opening one is never a way to create it by mistake. A read-only session opens the
//! file read-only.
use super::objects::{Definition, Place, TableColumn, TableDesign, TableIndex, SQLITE_NEW};
use super::{Collector, Column, Node, Result, Shared, Target};
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::OptionalExtension;
use rusqlite::{types::ValueRef, Connection, OpenFlags};

pub(crate) struct Live {
    conn: Connection,
    pub server: String,
}

pub(crate) fn open(shared: &Shared, target: &Target) -> Result<Live> {
    let path = std::path::Path::new(&target.database);
    if target.database.is_empty() {
        return Err("Choose the SQLite file.".into());
    }
    if !path.is_file() {
        return Err(format!("{} is not a file here.", target.database));
    }
    let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
    flags |= if target.read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let conn = Connection::open_with_flags(path, flags)
        .map_err(|e| format!("SQLite could not open the file: {e}"))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    // Reading the schema tells a file that is not a database apart now, not at the first query.
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
        .map_err(|e| format!("This is not a SQLite database: {e}"))?;
    shared.update(|s| {
        s.security = "A file on this computer.".into();
    });
    Ok(Live {
        server: format!("SQLite {}", rusqlite::version()),
        conn,
    })
}

fn text(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(n) => Some(n.to_string()),
        ValueRef::Real(n) => Some(n.to_string()),
        ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) => {
            let shown: String = bytes
                .iter()
                .take(4096)
                .map(|b| format!("{b:02X}"))
                .collect();
            Some(format!(
                "0x{shown}{}",
                if bytes.len() > 4096 { "…" } else { "" }
            ))
        }
    }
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

impl Live {
    pub fn children(&mut self, path: &[String]) -> Result<Vec<Node>> {
        let strings = |sql: &str, params: &[&dyn rusqlite::ToSql]| -> Result<Vec<String>> {
            let mut statement = self.conn.prepare(sql).map_err(|e| e.to_string())?;
            let names = statement
                .query_map(params, |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(names)
        };
        Ok(match path {
            [] => strings("SELECT name FROM pragma_database_list ORDER BY seq", &[])?
                .into_iter()
                .map(|name| node("database", name, path, true, String::new()))
                .collect(),
            [_] => ["Tables", "Views", "Indexes", "Triggers"]
                .iter()
                .map(|f| node("folder", f.to_string(), path, true, f.to_lowercase()))
                .collect(),
            [db, group] => {
                let (kind, inside) = match group.as_str() {
                    "Tables" => ("table", true),
                    "Views" => ("view", true),
                    "Indexes" => ("index", false),
                    "Triggers" => ("trigger", false),
                    _ => return Ok(Vec::new()),
                };
                let sql = format!(
                    "SELECT name FROM {}.sqlite_schema WHERE type = ?1 AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY 1",
                    quoted(db)
                );
                strings(&sql, &[&kind])?
                    .into_iter()
                    .map(|name| node(kind, name, path, inside, String::new()))
                    .collect()
            }
            [db, _, table] => {
                let mut statement = self
                    .conn
                    .prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info(?1, ?2) ORDER BY cid")
                    .map_err(|e| e.to_string())?;
                let rows = statement
                    .query_map([table, db], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, bool>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })
                    .map_err(|e| e.to_string())?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                rows.into_iter()
                    .map(|(name, kind, not_null, key)| {
                        let mut detail = kind;
                        if not_null {
                            detail.push_str(" not null");
                        }
                        if key > 0 {
                            detail.push_str(" primary key");
                        }
                        node("column", name, path, false, detail.trim().to_string())
                    })
                    .collect()
            }
            _ => Vec::new(),
        })
    }
    /// The statement SQLite keeps for a view, trigger, table or index.
    pub fn definition(&mut self, place: &Place, path: &[String], kind: &str) -> Result<Definition> {
        let sql = format!(
            "SELECT sql FROM {}.sqlite_schema WHERE type = ?1 AND name = ?2",
            quoted(&place.database)
        );
        let found: Option<Option<String>> = self
            .conn
            .query_row(&sql, [kind, place.name.as_str()], |row| row.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        let text =
            found.ok_or_else(|| format!("{} is not there: read the tree again.", place.name))?;
        let editable = text.is_some() && ["view", "trigger"].contains(&kind);
        if kind == "table" {
            let text = text.unwrap_or_default();
            // Making the table again keeps columns, types, nulls, defaults, the key, indexes and
            // triggers; a table with more than that is shown, not changed.
            let upper = text.to_uppercase();
            let kept_out: Vec<&str> = [
                ("CHECK", "CHECK"),
                ("REFERENCES", "REFERENCES"),
                ("COLLATE", "COLLATE"),
                ("GENERATED", "generated columns"),
                ("UNIQUE", "UNIQUE"),
                ("WITHOUT ROWID", "WITHOUT ROWID"),
            ]
            .iter()
            .filter(|(word, _)| upper.contains(word))
            .map(|(_, said)| *said)
            .collect();
            let table = if kept_out.is_empty() {
                Some(self.table_design(place, &upper)?)
            } else {
                None
            };
            return Ok(Definition {
                kind: kind.into(),
                path: path.to_vec(),
                database: place.database.clone(),
                schema: String::new(),
                name: place.name.clone(),
                note: if kept_out.is_empty() {
                    "Change its columns, types, nulls, defaults and primary key in the designer. SQLite changes a table by making it again: its rows, indexes and triggers come with it, in one transaction.".into()
                } else {
                    format!(
                        "This table has {} in its statement, which making it again would not keep, so it is not changed here; this is the statement that made it.",
                        kept_out.join(", ")
                    )
                },
                editable: kept_out.is_empty(),
                text,
                table,
            });
        }
        Ok(Definition {
            kind: kind.into(),
            path: path.to_vec(),
            database: place.database.clone(),
            schema: String::new(),
            name: place.name.clone(),
            note: match (kind, &text) {
                (_, None) => "SQLite made this itself, for a key; it has no statement of its own.".into(),
                ("view" | "trigger", _) => "Saving drops the old one and makes the new one, in one transaction kept only if both succeed.".into(),
                ("table", _) => "The statement that made the table. Changing a SQLite table's columns is not there yet.".into(),
                _ => "The statement that made it.".into(),
            },
            text: text.unwrap_or_default(),
            editable,
            table: None,
        })
    }
    fn table_design(&mut self, place: &Place, upper: &str) -> Result<TableDesign> {
        let db = quoted(&place.database);
        let mut statement = self
            .conn
            .prepare(&format!("PRAGMA {db}.table_xinfo({})", quoted(&place.name)))
            .map_err(|e| e.to_string())?;
        let rows: Vec<(String, String, bool, Option<String>, i64)> = statement
            .query_map([], |row| {
                Ok((
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, i64>(3)? != 0,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<std::result::Result<_, _>>()
            .map_err(|e| e.to_string())?;
        drop(statement);
        let mut keyed: Vec<(i64, String)> = rows
            .iter()
            .filter(|r| r.4 > 0)
            .map(|r| (r.4, r.0.clone()))
            .collect();
        keyed.sort();
        let primary_key: Vec<String> = keyed.into_iter().map(|(_, n)| n).collect();
        let auto = upper.contains("AUTOINCREMENT") && primary_key.len() == 1;
        let mut design = TableDesign {
            columns: rows
                .into_iter()
                .map(|(name, data_type, not_null, default, _)| TableColumn {
                    identity: (auto && primary_key[0] == name).then(|| "AUTOINCREMENT".to_string()),
                    original: Some(name.clone()),
                    name,
                    data_type,
                    nullable: !not_null,
                    default,
                    default_name: None,
                    computed: None,
                })
                .collect(),
            primary_key,
            ..Default::default()
        };
        let mut list = self
            .conn
            .prepare(&format!("PRAGMA {db}.index_list({})", quoted(&place.name)))
            .map_err(|e| e.to_string())?;
        let indexes: Vec<(String, bool, String)> = list
            .query_map([], |row| {
                Ok((row.get(1)?, row.get::<_, i64>(2)? != 0, row.get(3)?))
            })
            .map_err(|e| e.to_string())?
            .collect::<std::result::Result<_, _>>()
            .map_err(|e| e.to_string())?;
        drop(list);
        for (name, unique, origin) in indexes.into_iter().filter(|i| i.2 == "c") {
            let mut info = self
                .conn
                .prepare(&format!("PRAGMA {db}.index_info({})", quoted(&name)))
                .map_err(|e| e.to_string())?;
            let keys: Vec<(String, bool)> = info
                .query_map([], |row| {
                    Ok((row.get::<_, Option<String>>(2)?.unwrap_or_default(), false))
                })
                .map_err(|e| e.to_string())?
                .collect::<std::result::Result<_, _>>()
                .map_err(|e| e.to_string())?;
            drop(info);
            let _ = origin;
            let definition: Option<String> = self
                .conn
                .query_row(
                    &format!(
                        "SELECT sql FROM {db}.sqlite_schema WHERE type = 'index' AND name = ?1"
                    ),
                    [&name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .flatten();
            design.indexes.push(TableIndex {
                name,
                unique,
                keys,
                definition,
                ..Default::default()
            });
        }
        let mut triggers = self
            .conn
            .prepare(&format!(
                "SELECT sql FROM {db}.sqlite_schema WHERE type = 'trigger' AND tbl_name = ?1 AND sql IS NOT NULL ORDER BY name"
            ))
            .map_err(|e| e.to_string())?;
        design.triggers = triggers
            .query_map([&place.name], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .collect::<std::result::Result<_, _>>()
            .map_err(|e| e.to_string())?;
        Ok(design)
    }
    /// Runs a change in one transaction, kept only if every statement succeeds. A table made again
    /// runs with foreign keys off and the old way of renaming (so that views naming the table are
    /// not checked half way), both as they were after, and its foreign keys checked before it is kept.
    pub fn apply(&mut self, statements: &[String]) -> Result<()> {
        if !self.conn.is_autocommit() {
            return Err("A transaction is open on this file: commit or roll it back first.".into());
        }
        let rebuild = statements
            .first()
            .is_some_and(|s| s.starts_with("CREATE TABLE") && s.contains(SQLITE_NEW));
        if rebuild {
            let pragma = |conn: &rusqlite::Connection, name: &str| -> i64 {
                conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
                    .unwrap_or(0)
            };
            let (keys, legacy) = (
                pragma(&self.conn, "foreign_keys"),
                pragma(&self.conn, "legacy_alter_table"),
            );
            let _ = self
                .conn
                .execute_batch("PRAGMA foreign_keys = OFF; PRAGMA legacy_alter_table = ON");
            let ran = self.run_all(statements, true);
            let _ = self.conn.execute_batch(&format!(
                "PRAGMA foreign_keys = {keys}; PRAGMA legacy_alter_table = {legacy}"
            ));
            return ran;
        }
        self.run_all(statements, false)
    }
    fn run_all(&mut self, statements: &[String], check_keys: bool) -> Result<()> {
        self.conn
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| format!("Nothing was changed: {e}"))?;
        for statement in statements {
            if let Err(error) = self.conn.execute_batch(statement) {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(format!("Nothing was changed: SQLite refused it. {error}"));
            }
        }
        if check_keys {
            let broken: i64 = self
                .conn
                .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                    row.get(0)
                })
                .unwrap_or(0);
            if broken > 0 {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(format!(
                    "Nothing was changed: {broken} rows would no longer match their foreign keys."
                ));
            }
        }
        if let Err(error) = self.conn.execute_batch("COMMIT") {
            let _ = self.conn.execute_batch("ROLLBACK");
            return Err(format!("Nothing was changed: {error}"));
        }
        Ok(())
    }
    pub fn execute(&mut self, sql: &str) -> Result<()> {
        self.conn.execute_batch(sql).map_err(|e| e.to_string())
    }
    pub fn in_transaction(&self) -> bool {
        !self.conn.is_autocommit()
    }
    /// Has SQLite refuse changes until the statement this returns runs.
    pub fn refuse_changes(&mut self) -> Result<Option<&'static str>> {
        let on: i64 = self
            .conn
            .pragma_query_value(None, "query_only", |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if on != 0 {
            return Ok(None);
        }
        self.execute("PRAGMA query_only = 1")?;
        Ok(Some("PRAGMA query_only = 0"))
    }
    pub fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        shared.set_canceller(Some(super::Canceller::Sqlite(
            self.conn.get_interrupt_handle(),
        )));
        let mut batch = rusqlite::Batch::new(&self.conn, sql);
        loop {
            if shared.cancelled() {
                return Err("Stopped.".into());
            }
            let mut statement = match batch.next() {
                Ok(Some(statement)) => statement,
                Ok(None) => return Ok(()),
                Err(error) => return Err(error.to_string()),
            };
            let count = statement.column_count();
            if count == 0 {
                let changed = statement.execute([]).map_err(|e| e.to_string())?;
                out.affected(changed as u64);
                continue;
            }
            let columns: Vec<Column> = statement
                .columns()
                .map(|c| Column {
                    name: c.name().to_string(),
                    kind: c.decl_type().unwrap_or("").to_string(),
                })
                .collect();
            out.begin(columns)?;
            let mut rows = statement.query([]).map_err(|e| e.to_string())?;
            loop {
                match rows.next() {
                    Ok(Some(row)) => {
                        let cells = (0..count)
                            .map(|i| row.get_ref(i).map(text).unwrap_or(None))
                            .collect();
                        if !out.row(cells) {
                            // SQLite reads rows only as they are asked for: nothing more is read.
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => return Err(error.to_string()),
                }
            }
        }
    }
}
