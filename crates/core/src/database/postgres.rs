//! PostgreSQL, over tokio-postgres. Queries go by the simple protocol, so a person's script may
//! hold several statements and every value comes back as the server writes it. Names in the tree
//! go as parameters.
use super::objects::{self, Definition, Place, TableColumn, TableDesign, TableIndex};
use super::{Collector, Column, Node, Opened, Result, Shared, Target};
use futures_util::StreamExt;
use std::sync::{Arc, Mutex};
use tokio_postgres::config::SslMode;
use tokio_postgres::{AsyncMessage, Client, SimpleQueryMessage};

pub(crate) struct Live {
    client: Client,
    notices: Arc<Mutex<Vec<String>>>,
    pub database: String,
    pub server: String,
}

fn spawn_connection<S, T>(
    mut connection: tokio_postgres::Connection<S, T>,
    notices: Arc<Mutex<Vec<String>>>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(message) =
            futures_util::future::poll_fn(|cx| connection.poll_message(cx)).await
        {
            match message {
                Ok(AsyncMessage::Notice(notice)) => {
                    if let Ok(mut kept) = notices.lock() {
                        if kept.len() < 200 {
                            kept.push(format!("{}: {}", notice.severity(), notice.message()));
                        }
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
}

pub(crate) async fn open(
    shared: &Shared,
    target: &Target,
    password: Option<&str>,
) -> std::result::Result<Live, Opened> {
    let mut config = tokio_postgres::Config::new();
    config
        .host(&target.host)
        .port(target.via.unwrap_or(target.port))
        .user(&target.user)
        .application_name("LinXTerm")
        .connect_timeout(std::time::Duration::from_secs(20));
    if !target.database.is_empty() {
        config.dbname(&target.database);
    }
    if let Some(password) = password {
        config.password(password);
    }
    if target.via.is_some() {
        // Through the tunnel, with the server's own name for its certificate.
        config.hostaddr(std::net::IpAddr::from([127, 0, 0, 1]));
    }
    if target.read_only {
        config.options("-c default_transaction_read_only=on");
    }
    let mode = target.tls.as_str();
    config.ssl_mode(match mode {
        "off" => SslMode::Disable,
        "require" | "verify" => SslMode::Require,
        _ => SslMode::Prefer,
    });
    let notices = Arc::new(Mutex::new(Vec::new()));
    let failed = |error: tokio_postgres::Error| {
        // The reason is often in the cause: "invalid configuration" says little by itself.
        let mut text = error.to_string();
        if let Some(cause) = std::error::Error::source(&error) {
            text = format!("{text}: {cause}");
        }
        if password.is_none() && text.contains("password missing") {
            Opened::NeedsPassword
        } else {
            let detail = error
                .as_db_error()
                .map(|e| e.message().to_string())
                .unwrap_or(text);
            Opened::Failed(format!("The server refused the connection: {detail}"))
        }
    };
    let (client, seen) = if mode == "off" {
        let (client, connection) = config
            .connect(tokio_postgres::NoTls)
            .await
            .map_err(failed)?;
        spawn_connection(connection, notices.clone());
        (client, None)
    } else {
        let (tls, seen) = super::tls::config(mode).map_err(Opened::Failed)?;
        let (client, connection) = config
            .connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls))
            .await
            .map_err(failed)?;
        spawn_connection(connection, notices.clone());
        (client, Some(seen))
    };
    let seen = seen
        .and_then(|s| s.lock().ok().map(|s| s.clone()))
        .unwrap_or_default();
    shared.update(|s| s.security = super::tls::describe(mode, &seen));
    let server = client
        .query_one("SELECT version()", &[])
        .await
        .map(|row| row.get::<_, String>(0))
        .unwrap_or_else(|_| "PostgreSQL".into());
    let database = client
        .query_one("SELECT current_database()", &[])
        .await
        .map(|row| row.get::<_, String>(0))
        .unwrap_or_else(|_| target.database.clone());
    Ok(Live {
        client,
        notices,
        database,
        server,
    })
}

pub(crate) async fn cancel(token: tokio_postgres::CancelToken) {
    match super::tls::config("prefer") {
        Ok((tls, _)) => {
            let _ = token
                .cancel_query(tokio_postgres_rustls::MakeRustlsConnect::new(tls))
                .await;
        }
        Err(_) => {
            let _ = token.cancel_query(tokio_postgres::NoTls).await;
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

impl Live {
    async fn names(
        &self,
        sql: &str,
        params: &[&(dyn tokio_postgres::types::ToSql + Sync)],
    ) -> Result<Vec<String>> {
        Ok(self
            .client
            .query(sql, params)
            .await
            .map_err(|e| e.to_string())?
            .iter()
            .map(|row| row.get::<_, String>(0))
            .collect())
    }
    pub async fn children(&mut self, path: &[String]) -> Result<Vec<Node>> {
        if let Some(db) = path.first() {
            if *db != self.database {
                return Err(format!("Use {db} to see what is in it."));
            }
        }
        Ok(match path {
            [] => self
                .names("SELECT datname::text FROM pg_database WHERE NOT datistemplate AND datallowconn ORDER BY 1", &[])
                .await?
                .into_iter()
                .map(|name| node("database", name, path, true, String::new()))
                .collect(),
            [_] => self
                .names("SELECT nspname::text FROM pg_namespace WHERE nspname NOT LIKE 'pg\\_toast%' AND nspname NOT LIKE 'pg\\_temp%' ORDER BY nspname IN ('pg_catalog', 'information_schema'), 1", &[])
                .await?
                .into_iter()
                .map(|name| node("schema", name, path, true, String::new()))
                .collect(),
            [_, _] => ["Tables", "Views", "Functions", "Procedures", "Triggers", "Sequences"]
                .iter()
                .map(|f| node("folder", f.to_string(), path, true, f.to_lowercase()))
                .collect(),
            [_, schema, group] => {
                let (sql, kind, inside) = match group.as_str() {
                    "Tables" => ("SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f') ORDER BY 1", "table", true),
                    "Views" => ("SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relkind IN ('v', 'm') ORDER BY 1", "view", true),
                    "Sequences" => ("SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relkind = 'S' ORDER BY 1", "sequence", false),
                    "Functions" => ("SELECT (p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')')::text FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = $1 AND p.prokind IN ('f', 'a', 'w') ORDER BY 1", "function", false),
                    "Procedures" => ("SELECT (p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')')::text FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = $1 AND p.prokind = 'p' ORDER BY 1", "procedure", false),
                    // A table's triggers, named with their table: triggers' names are kept by table.
                    "Triggers" => ("SELECT (t.tgname || ' ON ' || c.relname)::text FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND NOT t.tgisinternal ORDER BY 1", "trigger", false),
                    _ => return Ok(Vec::new()),
                };
                self.names(sql, &[schema])
                    .await?
                    .into_iter()
                    .map(|name| node(kind, name, path, inside, String::new()))
                    .collect()
            }
            [_, schema, _, table] => self
                .client
                .query(
                    "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2 AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
                    &[schema, table],
                )
                .await
                .map_err(|e| e.to_string())?
                .iter()
                .map(|row| {
                    let kind: String = row.get(1);
                    let detail = if row.get::<_, bool>(2) { format!("{kind} not null") } else { kind };
                    node("column", row.get(0), path, false, detail)
                })
                .collect(),
            _ => Vec::new(),
        })
    }
    /// An object's definition, or a table's design and the statement that makes it.
    pub async fn definition(
        &self,
        place: &Place,
        path: &[String],
        kind: &str,
    ) -> Result<Definition> {
        let mut definition = Definition {
            kind: kind.into(),
            path: path.to_vec(),
            database: place.database.clone(),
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
        let one = |rows: Vec<tokio_postgres::Row>| -> Option<tokio_postgres::Row> {
            rows.into_iter().next()
        };
        let saved = "Saving runs it in one transaction, kept only if it succeeds.";
        match kind {
            "function" | "procedure" => {
                let row = one(self.client.query(
                    "SELECT pg_get_functiondef(p.oid) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = $1 AND (p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')') = $2",
                    &[&place.schema, &place.name],
                ).await.map_err(|e| describe(&e))?).ok_or_else(gone)?;
                definition.text = row.get::<_, String>(0).trim_end().to_string();
                definition.editable = true;
                definition.note = format!("{saved} Changing its arguments is refused, as it would make a second one beside it.");
            }
            "view" => {
                let row = one(self.client.query(
                    "SELECT c.relkind::text, quote_ident(n.nspname) || '.' || quote_ident(c.relname), pg_get_viewdef(c.oid, true) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('v', 'm')",
                    &[&place.schema, &place.name],
                ).await.map_err(|e| describe(&e))?).ok_or_else(gone)?;
                let materialized = row.get::<_, String>(0) == "m";
                let name: String = row.get(1);
                let body: String = row.get(2);
                definition.text = format!(
                    "{} {name} AS\n{}",
                    if materialized {
                        "CREATE MATERIALIZED VIEW"
                    } else {
                        "CREATE OR REPLACE VIEW"
                    },
                    body.trim_end().trim_end_matches(';')
                );
                definition.editable = !materialized;
                definition.note = if materialized {
                    "A materialized view is made again as a query (DROP and CREATE); this is its statement.".into()
                } else {
                    format!("{saved} PostgreSQL keeps a view's columns: new ones may be added at the end.")
                };
            }
            "trigger" => {
                let (trigger, table) = objects::postgres_trigger(&place.name).ok_or_else(gone)?;
                let row = one(self.client.query(
                    "SELECT pg_get_triggerdef(t.oid, true) FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2 AND t.tgname = $3 AND NOT t.tgisinternal",
                    &[&place.schema, &table, &trigger],
                ).await.map_err(|e| describe(&e))?).ok_or_else(gone)?;
                definition.text = row.get(0);
                definition.editable = true;
                definition.note = format!("{saved} The trigger is dropped and made again; its function is edited under Functions.");
            }
            "sequence" => {
                let row = one(self.client.query(
                    "SELECT 'CREATE SEQUENCE ' || quote_ident(schemaname) || '.' || quote_ident(sequencename) || ' AS ' || data_type || ' INCREMENT BY ' || increment_by || ' MINVALUE ' || min_value || ' MAXVALUE ' || max_value || ' START WITH ' || start_value || ' CACHE ' || cache_size || CASE WHEN cycle THEN ' CYCLE' ELSE '' END FROM pg_sequences WHERE schemaname = $1 AND sequencename = $2",
                    &[&place.schema, &place.name],
                ).await.map_err(|e| describe(&e))?).ok_or_else(gone)?;
                definition.text = row.get(0);
                definition.note = "The statement that makes the sequence.".into();
            }
            "table" => {
                let design = self.table_design(place).await?;
                let extras: Vec<String> = self.client.query(
                    "SELECT 'ALTER TABLE ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname) || ' ADD CONSTRAINT ' || quote_ident(con.conname) || ' ' || pg_get_constraintdef(con.oid) || ';' FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2 AND con.contype <> 'p' ORDER BY con.conname",
                    &[&place.schema, &place.name],
                ).await.map_err(|e| describe(&e))?.iter().map(|r| r.get::<_, String>(0)).collect();
                definition.text = objects::postgres_table_script(place, &design, &extras);
                definition.editable = true;
                definition.note = "Change its columns, types, nulls, defaults and primary key in the designer; it runs in one transaction. The statement shows the table as PostgreSQL describes it.".into();
                definition.table = Some(design);
            }
            _ => return Err(format!("LinXTerm does not read a {kind}'s definition.")),
        }
        Ok(definition)
    }
    async fn table_design(&self, place: &Place) -> Result<TableDesign> {
        let rows = self.client.query(
            "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), NOT a.attnotnull, pg_get_expr(d.adbin, d.adrelid), a.attidentity::text, a.attgenerated::text FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p') AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
            &[&place.schema, &place.name],
        ).await.map_err(|e| describe(&e))?;
        if rows.is_empty() {
            return Err(format!(
                "{} is not there, or this account may not see it: read the tree again.",
                place.name
            ));
        }
        let mut design = TableDesign {
            columns: rows
                .iter()
                .map(|row| {
                    let name: String = row.get(0);
                    let default: Option<String> = row.get(3);
                    let identity = match row.get::<_, String>(4).as_str() {
                        "a" => Some("ALWAYS".to_string()),
                        "d" => Some("BY DEFAULT".to_string()),
                        _ => None,
                    };
                    let computed = (row.get::<_, String>(5) == "s")
                        .then(|| default.clone())
                        .flatten();
                    TableColumn {
                        original: Some(name.clone()),
                        name,
                        data_type: row.get(1),
                        nullable: row.get(2),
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
        for row in self.client.query(
            "SELECT con.conname::text, a.attname::text FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace CROSS JOIN LATERAL unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord) JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = k.attnum WHERE n.nspname = $1 AND c.relname = $2 AND con.contype = 'p' ORDER BY k.ord",
            &[&place.schema, &place.name],
        ).await.map_err(|e| describe(&e))? {
            design.primary_key_name = Some(row.get(0));
            design.primary_key.push(row.get(1));
        }
        for row in self.client.query(
            "SELECT i.relname::text, ix.indisunique, pg_get_indexdef(ix.indexrelid), ARRAY(SELECT a.attname::text FROM unnest(ix.indkey) WITH ORDINALITY AS k(attnum, ord) JOIN pg_attribute a ON a.attrelid = ix.indrelid AND a.attnum = k.attnum ORDER BY k.ord) FROM pg_index ix JOIN pg_class i ON i.oid = ix.indexrelid JOIN pg_class c ON c.oid = ix.indrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2 AND NOT ix.indisprimary AND NOT EXISTS (SELECT 1 FROM pg_constraint con WHERE con.conindid = ix.indexrelid) ORDER BY 1",
            &[&place.schema, &place.name],
        ).await.map_err(|e| describe(&e))? {
            let columns: Vec<String> = row.get(3);
            design.indexes.push(TableIndex {
                name: row.get(0),
                unique: row.get(1),
                keys: columns.into_iter().map(|c| (c, false)).collect(),
                definition: Some(row.get(2)),
                ..Default::default()
            });
        }
        Ok(design)
    }
    async fn function_count(&self, schema: &str, name: &str) -> Result<i64> {
        self.client
            .query_one("SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = $1 AND p.proname = $2", &[&schema, &name])
            .await
            .map(|r| r.get::<_, i64>(0))
            .map_err(|e| describe(&e))
    }
    /// Runs a change in one transaction, kept only if every statement succeeds. With `guard`
    /// (a schema and a function's name), a change that would make a second function of that name,
    /// by changing its arguments, is undone too.
    pub async fn apply(
        &mut self,
        statements: &[String],
        guard: Option<(&str, &str)>,
    ) -> Result<()> {
        let before = match guard {
            Some((schema, name)) => Some(self.function_count(schema, name).await?),
            None => None,
        };
        self.client
            .batch_execute("BEGIN")
            .await
            .map_err(|e| format!("Nothing was changed: {}", describe(&e)))?;
        let mut failed = None;
        for statement in statements {
            if let Err(error) = self.client.batch_execute(statement).await {
                let shown: String = statement.chars().take(400).collect();
                failed = Some(format!(
                    "Nothing was changed: PostgreSQL refused it. {}\nWhile running: {shown}",
                    describe(&error)
                ));
                break;
            }
        }
        if failed.is_none() {
            if let (Some((schema, name)), Some(before)) = (guard, before) {
                if self.function_count(schema, name).await? > before {
                    failed = Some("Nothing was changed: the arguments changed, which would make a second one beside this one. Change them as a query, with DROP and CREATE.".into());
                }
            }
        }
        if let Some(error) = failed {
            let _ = self.client.batch_execute("ROLLBACK").await;
            return Err(error);
        }
        if let Err(error) = self.client.batch_execute("COMMIT").await {
            let _ = self.client.batch_execute("ROLLBACK").await;
            return Err(format!("Nothing was changed: {}", describe(&error)));
        }
        Ok(())
    }
    pub async fn execute(&mut self, sql: &str) -> Result<()> {
        self.client
            .batch_execute(sql)
            .await
            .map_err(|e| describe(&e))
    }
    /// Has the server refuse changes until the statements this returns run. In an open transaction that
    /// holds as far as a savepoint, so that the transaction then goes on as it was.
    pub async fn refuse_changes(&mut self) -> Result<Option<&'static str>> {
        use tokio_postgres::error::SqlState;
        match self
            .client
            .batch_execute("SAVEPOINT linxterm_reading")
            .await
        {
            Ok(()) => {
                let undo =
                    "ROLLBACK TO SAVEPOINT linxterm_reading; RELEASE SAVEPOINT linxterm_reading";
                if let Err(error) = self.execute("SET TRANSACTION READ ONLY").await {
                    self.execute(undo).await?;
                    return Err(error);
                }
                Ok(Some(undo))
            }
            Err(error) if error.code() == Some(&SqlState::IN_FAILED_SQL_TRANSACTION) => {
                Err(describe(&error))
            }
            Err(_) => {
                let on = self
                    .client
                    .simple_query("SHOW default_transaction_read_only")
                    .await
                    .is_ok_and(|rows| {
                        rows.iter().any(|row| {
                            matches!(row, SimpleQueryMessage::Row(row) if row.get(0) == Some("on"))
                        })
                    });
                // Servers that only speak PostgreSQL's protocol may not have the setting.
                let set = !on
                    && self
                        .execute("SET default_transaction_read_only = on")
                        .await
                        .is_ok();
                Ok(set.then_some("SET default_transaction_read_only = off"))
            }
        }
    }
    pub async fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        if let Ok(mut kept) = self.notices.lock() {
            kept.clear();
        }
        let token = self.client.cancel_token();
        shared.set_canceller(Some(super::Canceller::Postgres(token.clone())));
        let stream = self
            .client
            .simple_query_raw(sql)
            .await
            .map_err(|e| describe(&e))?;
        futures_util::pin_mut!(stream);
        let mut keeping = true;
        let mut stopped_early = false;
        let mut described = false;
        let outcome = loop {
            let Some(message) = stream.next().await else {
                break Ok(());
            };
            match message {
                Ok(SimpleQueryMessage::RowDescription(columns)) => {
                    out.begin(
                        columns
                            .iter()
                            .map(|c| Column {
                                name: c.name().to_string(),
                                kind: String::new(),
                            })
                            .collect(),
                    )?;
                    described = true;
                    keeping = true;
                }
                Ok(SimpleQueryMessage::Row(row)) => {
                    if keeping {
                        let cells = (0..row.len())
                            .map(|i| row.get(i).map(String::from))
                            .collect();
                        keeping = out.row(cells);
                        if !keeping && !stopped_early {
                            // The rest is not kept; the server is asked to stop sending it. The
                            // request is waited for: one still on its way when this query ends
                            // would stop the next one instead, while an idle server ignores it.
                            stopped_early = true;
                            let _ = tokio::time::timeout(
                                std::time::Duration::from_secs(5),
                                cancel(token.clone()),
                            )
                            .await;
                        }
                    }
                }
                Ok(SimpleQueryMessage::CommandComplete(count)) => {
                    if !described {
                        out.affected(count);
                    }
                    described = false;
                }
                Ok(_) => {}
                Err(_) if stopped_early => break Ok(()),
                Err(error) => break Err(describe(&error)),
            }
        };
        if let Ok(mut kept) = self.notices.lock() {
            for notice in kept.drain(..) {
                out.message(notice);
            }
        }
        outcome
    }
}

/// A server error with its position and hint, as a person needs it.
fn describe(error: &tokio_postgres::Error) -> String {
    match error.as_db_error() {
        Some(db) => {
            let mut text = format!("{}: {}", db.severity(), db.message());
            if let Some(detail) = db.detail() {
                text.push_str(&format!(" ({detail})"));
            }
            if let Some(hint) = db.hint() {
                text.push_str(&format!(" Hint: {hint}"));
            }
            if let Some(tokio_postgres::error::ErrorPosition::Original(at)) = db.position() {
                text.push_str(&format!(" At character {at}."));
            }
            text
        }
        None => error.to_string(),
    }
}
