//! MariaDB and MySQL, over mysql_async. The server may not read files from this computer
//! (LOAD DATA LOCAL has no handler, so it is refused). Names in the tree go as parameters.
use super::objects::{backtick, Definition, Place, TableColumn, TableDesign, TableIndex};
use super::{Collector, Column, Node, Opened, Result, Shared, Target};
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Opts, OptsBuilder, SslOpts, Value};

pub(crate) struct Live {
    conn: Conn,
    opts: Opts,
    pub database: String,
    pub server: String,
}

fn options(target: &Target, password: Option<&str>, tls: Option<SslOpts>) -> Opts {
    let mut builder = OptsBuilder::default()
        .ip_or_hostname(if target.via.is_some() {
            "127.0.0.1".to_string()
        } else {
            target.host.clone()
        })
        .tcp_port(target.via.unwrap_or(target.port))
        .user(Some(target.user.clone()))
        .pass(password.map(String::from))
        .prefer_socket(false)
        .ssl_opts(tls)
        .stmt_cache_size(0);
    if !target.database.is_empty() {
        builder = builder.db_name(Some(target.database.clone()));
    }
    if target.read_only {
        builder = builder.init(vec!["SET SESSION TRANSACTION READ ONLY"]);
    }
    builder.into()
}

fn tls_for(mode: &str) -> Option<SslOpts> {
    match mode {
        "off" => None,
        "verify" => Some(SslOpts::default()),
        _ => Some(
            SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true),
        ),
    }
}

fn failed(error: mysql_async::Error, asked_password: bool) -> Opened {
    let text = error.to_string();
    if !asked_password && text.contains("using password: NO") {
        Opened::NeedsPassword
    } else {
        Opened::Failed(format!("The server refused the connection: {text}"))
    }
}

pub(crate) async fn open(
    shared: &Shared,
    target: &Target,
    password: Option<&str>,
) -> std::result::Result<Live, Opened> {
    let mode = target.tls.as_str();
    let first = Conn::new(options(target, password, tls_for(mode))).await;
    let (conn, encrypted) = match first {
        Ok(conn) => (conn, mode != "off"),
        // "prefer" encrypts when the server can, and goes on without when it cannot.
        Err(error)
            if matches!(mode, "" | "prefer")
                && error.to_string().to_lowercase().contains("ssl") =>
        {
            match Conn::new(options(target, password, None)).await {
                Ok(conn) => (conn, false),
                Err(error) => return Err(failed(error, password.is_some())),
            }
        }
        Err(error) => return Err(failed(error, password.is_some())),
    };
    // Kept for stopping a query from a connection of its own, which signs in as this one did.
    let opts = options(
        target,
        password,
        tls_for(if encrypted { mode } else { "off" }),
    );
    let (major, minor, patch) = conn.server_version();
    let mut live = Live {
        conn,
        opts,
        database: target.database.clone(),
        server: format!("MySQL protocol, server {major}.{minor}.{patch}"),
    };
    if let Ok(Some(version)) = live.conn.query_first::<String, _>("SELECT VERSION()").await {
        live.server = version;
    }
    if live.database.is_empty() {
        if let Ok(Some(Some(name))) = live
            .conn
            .query_first::<Option<String>, _>("SELECT DATABASE()")
            .await
        {
            live.database = name;
        }
    }
    shared.update(|s| {
        s.security = match (encrypted, mode) {
            (false, "off") => "Not encrypted: chosen in the session.".into(),
            (false, _) => "Not encrypted: the server offered no encryption.".into(),
            (true, "verify") => "Encrypted; the certificate was checked.".into(),
            (true, _) => "Encrypted; the certificate was not checked.".into(),
        };
    });
    Ok(live)
}

/// Stops the query running on connection `id`, from a connection of its own.
pub(crate) async fn cancel(opts: Opts, id: u32) {
    if let Ok(mut conn) = Conn::new(opts).await {
        let _ = conn.query_drop(format!("KILL QUERY {id}")).await;
        let _ = conn.disconnect().await;
    }
}

/// A value of the text protocol as text; bytes that are not UTF-8 are shown in hex.
fn text(value: Value) -> Option<String> {
    match value {
        Value::NULL => None,
        Value::Bytes(bytes) => Some(match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => {
                let bytes = error.into_bytes();
                let shown: String = bytes
                    .iter()
                    .take(4096)
                    .map(|b| format!("{b:02X}"))
                    .collect();
                format!("0x{shown}{}", if bytes.len() > 4096 { "…" } else { "" })
            }
        }),
        Value::Int(n) => Some(n.to_string()),
        Value::UInt(n) => Some(n.to_string()),
        Value::Float(n) => Some(n.to_string()),
        Value::Double(n) => Some(n.to_string()),
        other => Some(other.as_sql(true).trim_matches('\'').to_string()),
    }
}

fn kind_of(column: &mysql_async::Column) -> String {
    format!("{:?}", column.column_type())
        .trim_start_matches("MYSQL_TYPE_")
        .to_ascii_lowercase()
}

fn folder(name: &str, path: &[String], detail: &str) -> Node {
    let mut at = path.to_vec();
    at.push(name.into());
    Node {
        kind: "folder".into(),
        name: name.into(),
        path: at,
        has_children: true,
        detail: detail.into(),
    }
}

impl Live {
    async fn names(&mut self, sql: &str, params: Vec<String>) -> Result<Vec<String>> {
        self.conn
            .exec::<String, _, _>(sql, params)
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn children(&mut self, path: &[String]) -> Result<Vec<Node>> {
        let leaf = |kind: &str, name: String, path: &[String], has_children: bool| {
            let mut at = path.to_vec();
            at.push(name.clone());
            Node {
                kind: kind.into(),
                name,
                path: at,
                has_children,
                detail: String::new(),
            }
        };
        Ok(match path {
            [] => self
                .conn
                .query::<String, _>("SHOW DATABASES")
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|name| leaf("database", name, path, true))
                .collect(),
            [_] => vec![
                folder("Tables", path, "tables"),
                folder("Views", path, "views"),
                folder("Procedures", path, "procedures"),
                folder("Functions", path, "functions"),
                folder("Triggers", path, "triggers"),
            ],
            [db, group] => {
                let (sql, kind, inside) = match group.as_str() {
                    "Tables" => ("SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_TYPE = 'BASE TABLE' ORDER BY 1", "table", true),
                    "Views" => ("SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_TYPE = 'VIEW' ORDER BY 1", "view", true),
                    "Procedures" => ("SELECT ROUTINE_NAME FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? AND ROUTINE_TYPE = 'PROCEDURE' ORDER BY 1", "procedure", false),
                    "Functions" => ("SELECT ROUTINE_NAME FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? AND ROUTINE_TYPE = 'FUNCTION' ORDER BY 1", "function", false),
                    "Triggers" => ("SELECT TRIGGER_NAME FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA = ? ORDER BY 1", "trigger", false),
                    _ => return Ok(Vec::new()),
                };
                self.names(sql, vec![db.clone()])
                    .await?
                    .into_iter()
                    .map(|name| leaf(kind, name, path, inside))
                    .collect()
            }
            [db, _, table] => self
                .conn
                .exec::<(String, String, String), _, _>(
                    "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION",
                    (db.clone(), table.clone()),
                )
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|(name, kind, nullable)| {
                    let mut node = leaf("column", name, path, false);
                    node.detail = if nullable == "NO" { format!("{kind} not null") } else { kind };
                    node
                })
                .collect(),
            _ => Vec::new(),
        })
    }
    /// Each row's cells as text, for a query with parameters.
    async fn rows(&mut self, sql: &str, params: Vec<String>) -> Result<Vec<Vec<Option<String>>>> {
        let rows: Vec<mysql_async::Row> = self
            .conn
            .exec(sql, params)
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| row.unwrap().into_iter().map(text).collect())
            .collect())
    }
    /// An object's definition as SHOW CREATE writes it, or a table's design.
    pub async fn definition(
        &mut self,
        place: &Place,
        path: &[String],
        kind: &str,
    ) -> Result<Definition> {
        let (word, column) = match kind {
            "procedure" => ("PROCEDURE", "Create Procedure"),
            "function" => ("FUNCTION", "Create Function"),
            "view" => ("VIEW", "Create View"),
            "trigger" => ("TRIGGER", "SQL Original Statement"),
            "table" => ("TABLE", "Create Table"),
            _ => return Err(format!("LinXTerm does not read a {kind}'s definition.")),
        };
        let row: Option<mysql_async::Row> = self
            .conn
            .query_first(format!(
                "SHOW CREATE {word} {}.{}",
                backtick(&place.database),
                backtick(&place.name)
            ))
            .await
            .map_err(|e| {
                format!(
                    "{} is not there, or this account may not see it: {e}",
                    place.name
                )
            })?;
        let row =
            row.ok_or_else(|| format!("{} is not there: read the tree again.", place.name))?;
        let at = row
            .columns_ref()
            .iter()
            .position(|c| c.name_str() == column)
            .ok_or("The server did not give the definition.")?;
        let text_of = row.as_ref(at).cloned().and_then(text);
        let mut definition = Definition {
            kind: kind.into(),
            path: path.to_vec(),
            database: place.database.clone(),
            schema: String::new(),
            name: place.name.clone(),
            ..Default::default()
        };
        match text_of {
            Some(text) => {
                definition.text = text;
                definition.editable = true;
            }
            None => {
                definition.note =
                    "The server gave no definition: this account may not see it.".into();
                return Ok(definition);
            }
        }
        definition.note = match kind {
            "view" => "Saving runs it as CREATE OR REPLACE VIEW in its own database.".into(),
            "table" => {
                definition.table = Some(self.table_design(place).await?);
                "Change its columns, types, nulls, defaults and primary key in the designer; the change runs as one ALTER TABLE, whole or not at all. The statement is the server's own.".into()
            }
            _ => "Saving drops it and makes it again in its own database. MariaDB and MySQL have no transaction for this: if the new one is refused, LinXTerm puts the old one back straight away.".into(),
        };
        Ok(definition)
    }
    async fn table_design(&mut self, place: &Place) -> Result<TableDesign> {
        let mariadb = self.server.contains("MariaDB");
        let both = vec![place.database.clone(), place.name.clone()];
        let columns = self
            .rows(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT, EXTRA, GENERATION_EXPRESSION FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION",
                both.clone(),
            )
            .await?;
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
                    let extra = cell(4).unwrap_or_default().to_lowercase();
                    let identity = extra
                        .contains("auto_increment")
                        .then(|| "AUTO_INCREMENT".to_string());
                    let computed = extra
                        .contains("generated")
                        .then(|| cell(5))
                        .flatten()
                        .filter(|g| !g.is_empty() && !extra.contains("default_generated"));
                    let default = cell(3)
                        .filter(|d| !d.eq_ignore_ascii_case("NULL"))
                        .map(|d| {
                            // MySQL gives a literal default bare; MariaDB writes it as SQL.
                            if mariadb
                                || extra.contains("default_generated")
                                || d.parse::<f64>().is_ok()
                                || d.starts_with('\'')
                            {
                                d
                            } else {
                                format!("'{}'", d.replace('\'', "''"))
                            }
                        });
                    TableColumn {
                        original: Some(name.clone()),
                        name,
                        data_type: cell(1).unwrap_or_default(),
                        nullable: cell(2).as_deref() == Some("YES"),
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
        for row in self
            .rows(
                "SELECT INDEX_NAME, NON_UNIQUE, COLUMN_NAME FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY INDEX_NAME = 'PRIMARY' DESC, INDEX_NAME, SEQ_IN_INDEX",
                both,
            )
            .await?
        {
            let cell = |i: usize| row.get(i).cloned().flatten().unwrap_or_default();
            let name = cell(0);
            if name == "PRIMARY" {
                design.primary_key_name = Some(name);
                design.primary_key.push(cell(2));
                continue;
            }
            if design.indexes.last().is_none_or(|last| last.name != name) {
                design.indexes.push(TableIndex {
                    name,
                    unique: cell(1) == "0",
                    ..Default::default()
                });
            }
            let index = design.indexes.last_mut().expect("pushed above");
            index.keys.push((cell(2), false));
        }
        Ok(design)
    }
    /// Runs a change's statements in order. The server keeps each as it runs; a definition runs in
    /// its own database, and the database in use is chosen again after.
    pub async fn apply(
        &mut self,
        database: &str,
        statements: &[String],
        in_database: bool,
    ) -> Result<()> {
        let previous = self.database.clone();
        let switch = in_database && previous != database;
        if switch {
            self.conn
                .query_drop(format!("USE {}", backtick(database)))
                .await
                .map_err(|e| format!("Nothing was changed: {e}"))?;
        }
        let mut failed = None;
        for (done, statement) in statements.iter().enumerate() {
            if let Err(error) = self.conn.query_drop(statement.as_str()).await {
                let shown: String = statement.chars().take(400).collect();
                failed = Some(if done == 0 {
                    format!("Nothing was changed: the server refused it. {error}\nWhile running: {shown}")
                } else {
                    format!(
                        "The server refused statement {} of {}: {error}\nWhile running: {shown}",
                        done + 1,
                        statements.len()
                    )
                });
                break;
            }
        }
        if switch && !previous.is_empty() {
            let _ = self
                .conn
                .query_drop(format!("USE {}", backtick(&previous)))
                .await;
        }
        failed.map_or(Ok(()), Err)
    }
    pub async fn execute(&mut self, sql: &str) -> Result<()> {
        self.conn.query_drop(sql).await.map_err(|e| e.to_string())
    }
    pub async fn use_database(&mut self, name: &str) -> Result<()> {
        let quoted = format!("`{}`", name.replace('`', "``"));
        self.conn
            .query_drop(format!("USE {quoted}"))
            .await
            .map_err(|e| e.to_string())?;
        self.database = name.into();
        Ok(())
    }
    /// Has the server refuse changes until the statement this returns runs. It holds for the
    /// transactions that begin from now on, not for one that is open.
    pub async fn refuse_changes(&mut self) -> Option<&'static str> {
        let on = self
            .conn
            .query_first::<(String, String), _>("SHOW SESSION VARIABLES WHERE Variable_name IN ('transaction_read_only', 'tx_read_only') AND Value = 'ON'")
            .await;
        // Servers that only speak MySQL's protocol may not have the setting.
        (matches!(on, Ok(None))
            && self
                .execute("SET SESSION TRANSACTION READ ONLY")
                .await
                .is_ok())
        .then_some("SET SESSION TRANSACTION READ WRITE")
    }
    pub async fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        let (opts, id) = (self.opts.clone(), self.conn.id());
        shared.set_canceller(Some(super::Canceller::MySql(Box::new(opts.clone()), id)));
        let mut result = self.conn.query_iter(sql).await.map_err(|e| e.to_string())?;
        let mut stopped_early = false;
        while let Some(columns) = result.columns() {
            if columns.is_empty() {
                out.affected(result.affected_rows());
                result.next().await.map_err(|e| e.to_string())?;
                continue;
            }
            out.begin(
                columns
                    .iter()
                    .map(|c| Column {
                        name: c.name_str().into_owned(),
                        kind: kind_of(c),
                    })
                    .collect(),
            )?;
            let mut keeping = true;
            loop {
                let row = match result.next().await {
                    Ok(Some(row)) => row,
                    Ok(None) => break,
                    // Stopped because no more rows were kept: what was kept is the answer.
                    Err(_) if stopped_early => return Ok(()),
                    Err(error) => return Err(error.to_string()),
                };
                if keeping {
                    keeping = out.row(row.unwrap().into_iter().map(text).collect());
                    if !keeping && !stopped_early {
                        // The rest is not kept; the server is asked to stop sending it. The stop
                        // is waited for, so that it cannot reach the next statement instead.
                        stopped_early = true;
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(5),
                            cancel(opts.clone(), id),
                        )
                        .await;
                    }
                }
            }
        }
        if result.warnings() > 0 {
            out.message(format!("The server gave {} warnings.", result.warnings()));
        }
        Ok(())
    }
}
