//! SQL Server, over tiberius. A SQL account and password; this computer's own sign-in (SSPI on
//! Windows, the Kerberos ticket on Linux); or, on Windows, a Windows account and its password.
//! Stopping a query uses SQL Server's own attention request on the same connection. SQL Server has
//! no read-only session, so a read-only session refuses what LinXTerm reads as a change and runs
//! the rest in a transaction it rolls back.
use super::objects::{self, Definition, Place, TableColumn, TableDesign, TableIndex};
use super::{Collector, Column, Node, Opened, Result, Shared, Target};
use futures_util::TryStreamExt;
use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel, FromSql, QueryItem};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

type Connection = Client<Compat<TcpStream>>;

pub(crate) struct Live {
    client: Connection,
    read_only: bool,
    pub database: String,
    pub server: String,
}

fn config(target: &Target, password: Option<&str>) -> std::result::Result<Config, Opened> {
    let mut config = Config::new();
    match target.via {
        Some(port) => {
            // Through the tunnel, with the server's own name for its certificate.
            config.host("127.0.0.1");
            config.port(port);
            config.hostname_in_certificate(&target.host);
        }
        None => {
            config.host(&target.host);
            config.port(target.port);
        }
    }
    config.application_name("LinXTerm");
    if !target.database.is_empty() {
        config.database(&target.database);
    }
    match target.tls.as_str() {
        // Only the sign-in is encrypted, as SQL Server does when encryption is off.
        "off" => config.encryption(EncryptionLevel::Off),
        "verify" => config.encryption(EncryptionLevel::Required),
        "require" => {
            config.encryption(EncryptionLevel::Required);
            config.trust_cert();
        }
        _ => {
            config.encryption(EncryptionLevel::On);
            config.trust_cert();
        }
    }
    let auth = match target.auth.as_str() {
        "integrated" => integrated()?,
        "windows" => windows_account(&target.user, password)?,
        _ => match password {
            Some(password) => AuthMethod::sql_server(&target.user, password),
            None => return Err(Opened::NeedsPassword),
        },
    };
    config.authentication(auth);
    Ok(config)
}

#[cfg(any(windows, target_os = "linux"))]
fn integrated() -> std::result::Result<AuthMethod, Opened> {
    Ok(AuthMethod::Integrated)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn integrated() -> std::result::Result<AuthMethod, Opened> {
    Err(Opened::Failed(
        "This computer's sign-in is not offered here.".into(),
    ))
}

#[cfg(windows)]
fn windows_account(user: &str, password: Option<&str>) -> std::result::Result<AuthMethod, Opened> {
    match password {
        Some(password) => Ok(AuthMethod::windows(user, password)),
        None => Err(Opened::NeedsPassword),
    }
}
#[cfg(not(windows))]
fn windows_account(_: &str, _: Option<&str>) -> std::result::Result<AuthMethod, Opened> {
    Err(Opened::Failed(
        "A Windows account with its password signs in from Windows. On Linux, sign in to the domain (kinit) and choose This computer's sign-in.".into(),
    ))
}

async fn connect_once(config: Config) -> tiberius::Result<Connection> {
    let tcp = TcpStream::connect(config.get_addr()).await?;
    tcp.set_nodelay(true)?;
    Client::connect(config, tcp.compat_write()).await
}

fn refused(error: tiberius::error::Error, password: Option<&str>, auth: &str) -> Opened {
    let text = error.to_string();
    // 18456 is SQL Server's "Login failed".
    if password.is_none() && auth.is_empty() && text.contains("18456") {
        return Opened::NeedsPassword;
    }
    Opened::Failed(format!("The server refused the connection: {text}"))
}

pub(crate) async fn open(
    shared: &Shared,
    target: &Target,
    password: Option<&str>,
) -> std::result::Result<Live, Opened> {
    let mut config = config(target, password)?;
    let client = match connect_once(config.clone()).await {
        Ok(client) => client,
        // A server may send the client to another, as Azure SQL does.
        Err(tiberius::error::Error::Routing { host, port }) => {
            config.host(&host);
            config.port(port);
            connect_once(config)
                .await
                .map_err(|e| refused(e, password, &target.auth))?
        }
        Err(error) => return Err(refused(error, password, &target.auth)),
    };
    let mut live = Live {
        client,
        read_only: target.read_only,
        database: target.database.clone(),
        server: "SQL Server".into(),
    };
    if let Ok(Some(version)) = live.one("SELECT @@VERSION").await {
        live.server = version
            .lines()
            .next()
            .unwrap_or("SQL Server")
            .trim()
            .to_string();
    }
    if let Ok(Some(name)) = live.one("SELECT DB_NAME()").await {
        live.database = name;
    }
    let encrypted = live
        .one("SELECT CAST(encrypt_option AS nvarchar(10)) FROM sys.dm_exec_connections WHERE session_id = @@SPID")
        .await
        .ok()
        .flatten()
        .is_some_and(|e| e.eq_ignore_ascii_case("TRUE"));
    let mode = target.tls.as_str();
    shared.update(|s| {
        s.security = match (encrypted, mode) {
            (false, "off") => "Only the sign-in is encrypted: chosen in the session.".into(),
            (false, _) => "Only the sign-in is encrypted: the server offered no more.".into(),
            (true, "verify") => "Encrypted; the certificate was checked.".into(),
            (true, _) => "Encrypted; the certificate was not checked.".into(),
        };
    });
    Ok(live)
}

fn bracket(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

/// A value as text. Dates and times are written as SQL Server writes them, in ISO form.
fn text(data: ColumnData<'static>) -> Option<String> {
    use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
    let shown = match &data {
        ColumnData::U8(v) => v.map(|v| v.to_string()),
        ColumnData::I16(v) => v.map(|v| v.to_string()),
        ColumnData::I32(v) => v.map(|v| v.to_string()),
        ColumnData::I64(v) => v.map(|v| v.to_string()),
        ColumnData::F32(v) => v.map(|v| v.to_string()),
        ColumnData::F64(v) => v.map(|v| v.to_string()),
        ColumnData::Bit(v) => v.map(|v| if v { "1" } else { "0" }.to_string()),
        ColumnData::String(v) => v.as_ref().map(|v| v.to_string()),
        ColumnData::Guid(v) => v.map(|v| v.to_string().to_uppercase()),
        ColumnData::Binary(v) => v.as_ref().map(|bytes| {
            let shown: String = bytes
                .iter()
                .take(4096)
                .map(|b| format!("{b:02X}"))
                .collect();
            format!("0x{shown}{}", if bytes.len() > 4096 { "…" } else { "" })
        }),
        ColumnData::Numeric(v) => v.map(|v| v.to_string()),
        ColumnData::Xml(v) => v.as_ref().map(|v| v.to_string()),
        ColumnData::DateTime(_) | ColumnData::SmallDateTime(_) | ColumnData::DateTime2(_) => {
            NaiveDateTime::from_sql(&data)
                .ok()
                .flatten()
                .map(|v| v.to_string())
        }
        ColumnData::Date(_) => NaiveDate::from_sql(&data)
            .ok()
            .flatten()
            .map(|v| v.to_string()),
        ColumnData::Time(_) => NaiveTime::from_sql(&data)
            .ok()
            .flatten()
            .map(|v| v.to_string()),
        ColumnData::DateTimeOffset(_) => DateTime::<FixedOffset>::from_sql(&data)
            .ok()
            .flatten()
            .map(|v| v.to_string()),
        #[allow(unreachable_patterns)]
        _ => Some(format!("{data:?}")),
    };
    shown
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
    async fn one(&mut self, sql: &str) -> tiberius::Result<Option<String>> {
        let row = self.client.simple_query(sql).await?.into_row().await?;
        Ok(row.and_then(|r| r.into_iter().next()).and_then(text))
    }
    async fn names(&mut self, sql: &str, param: &str) -> Result<Vec<String>> {
        let rows = self
            .client
            .query(sql, &[&param])
            .await
            .map_err(|e| e.to_string())?
            .into_first_result()
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.into_iter().next().and_then(text))
            .collect())
    }
    pub async fn children(&mut self, path: &[String]) -> Result<Vec<Node>> {
        Ok(match path {
            [] => {
                let rows = self
                    .client
                    .simple_query(
                        "SELECT name FROM sys.databases WHERE HAS_DBACCESS(name) = 1 ORDER BY name",
                    )
                    .await
                    .map_err(|e| e.to_string())?
                    .into_first_result()
                    .await
                    .map_err(|e| e.to_string())?;
                rows.into_iter()
                    .filter_map(|r| r.into_iter().next().and_then(text))
                    .map(|name| node("database", name, path, true, String::new()))
                    .collect()
            }
            [db] => {
                let sql = format!(
                    "SELECT s.name FROM {0}.sys.schemas s WHERE s.name NOT IN ('sys', 'INFORMATION_SCHEMA', 'guest') AND s.name NOT LIKE 'db[_]%' AND s.name <> @P1 ORDER BY s.name",
                    bracket(db)
                );
                self.names(&sql, "")
                    .await?
                    .into_iter()
                    .map(|name| node("schema", name, path, true, String::new()))
                    .collect()
            }
            [_, _] => ["Tables", "Views", "Procedures", "Functions", "Triggers"]
                .iter()
                .map(|f| node("folder", f.to_string(), path, true, f.to_lowercase()))
                .collect(),
            [db, schema, group] => {
                let (from, kind, inside) = match group.as_str() {
                    "Tables" => ("sys.tables o", "table", true),
                    "Views" => ("sys.views o", "view", true),
                    "Procedures" => ("sys.procedures o", "procedure", false),
                    "Functions" => ("sys.objects o", "function", false),
                    "Triggers" => ("sys.objects o", "trigger", false),
                    _ => return Ok(Vec::new()),
                };
                let only_functions = match kind {
                    "function" => " AND o.type IN ('FN', 'IF', 'TF', 'FS', 'FT')",
                    // A table's DML triggers, in the schema of their table.
                    "trigger" => " AND o.type = 'TR'",
                    _ => "",
                };
                let sql = format!(
                    "SELECT o.name FROM {0}.{1} JOIN {0}.sys.schemas s ON s.schema_id = o.schema_id WHERE s.name = @P1{2} ORDER BY o.name",
                    bracket(db),
                    from,
                    only_functions
                );
                self.names(&sql, schema)
                    .await?
                    .into_iter()
                    .map(|name| node(kind, name, path, inside, String::new()))
                    .collect()
            }
            [db, schema, _, table] => {
                let sql = format!(
                    "SELECT c.name, ty.name + CASE WHEN ty.name IN ('varchar', 'char', 'varbinary', 'binary') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length AS varchar(10)) END + ')' WHEN ty.name IN ('nvarchar', 'nchar') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length / 2 AS varchar(10)) END + ')' ELSE '' END + CASE WHEN c.is_nullable = 0 THEN ' not null' ELSE '' END FROM {0}.sys.columns c JOIN {0}.sys.types ty ON ty.user_type_id = c.user_type_id WHERE c.object_id = OBJECT_ID(@P1) ORDER BY c.column_id",
                    bracket(db)
                );
                let qualified = format!("{}.{}.{}", bracket(db), bracket(schema), bracket(table));
                let rows = self
                    .client
                    .query(sql, &[&qualified.as_str()])
                    .await
                    .map_err(|e| e.to_string())?
                    .into_first_result()
                    .await
                    .map_err(|e| e.to_string())?;
                rows.into_iter()
                    .map(|r| {
                        let mut cells = r.into_iter();
                        let name = cells.next().and_then(text).unwrap_or_default();
                        let detail = cells.next().and_then(text).unwrap_or_default();
                        node("column", name, path, false, detail)
                    })
                    .collect()
            }
            _ => Vec::new(),
        })
    }
    /// Each row's cells as text, for a query with up to two parameters.
    async fn rows(&mut self, sql: &str, params: &[&str]) -> Result<Vec<Vec<Option<String>>>> {
        let values: Vec<&dyn tiberius::ToSql> =
            params.iter().map(|p| p as &dyn tiberius::ToSql).collect();
        let rows = self
            .client
            .query(sql, &values)
            .await
            .map_err(|e| e.to_string())?
            .into_first_result()
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|r| r.into_iter().map(text).collect())
            .collect())
    }
    /// An object's definition, or a table's design and the statement that would make it.
    pub async fn definition(
        &mut self,
        place: &Place,
        path: &[String],
        kind: &str,
    ) -> Result<Definition> {
        let qualified = format!(
            "{}.{}.{}",
            bracket(&place.database),
            bracket(&place.schema),
            bracket(&place.name)
        );
        let mut definition = Definition {
            kind: kind.into(),
            path: path.to_vec(),
            database: place.database.clone(),
            schema: place.schema.clone(),
            name: place.name.clone(),
            ..Default::default()
        };
        if kind == "table" {
            let design = self.table_design(place, &qualified).await?;
            let extras = self.table_extras(place, &qualified).await?;
            definition.text = objects::sqlserver_table_script(place, &design, &extras);
            definition.editable = true;
            definition.note = "Change its columns, types, nulls, defaults and primary key in the designer. The statement shows the table as SQL Server describes it.".into();
            definition.table = Some(design);
            return Ok(definition);
        }
        let sql = format!(
            "SELECT m.definition FROM {0}.sys.sql_modules m WHERE m.object_id = OBJECT_ID(@P1)",
            bracket(&place.database)
        );
        let rows = self.rows(&sql, &[&qualified]).await?;
        let Some(row) = rows.into_iter().next() else {
            return Err(format!(
                "{} is not there, or this account may not see it: read the tree again.",
                place.name
            ));
        };
        match row.into_iter().next().flatten() {
            Some(text) => {
                definition.text = text;
                definition.editable = true;
                definition.note = "Saving runs it as CREATE OR ALTER in its own database, in a transaction kept only if it succeeds.".into();
            }
            None => {
                definition.note = "SQL Server gave no definition: the object is encrypted, or this account may not see definitions (VIEW DEFINITION).".into();
            }
        }
        Ok(definition)
    }
    async fn table_design(&mut self, place: &Place, qualified: &str) -> Result<TableDesign> {
        let db = bracket(&place.database);
        let columns = self.rows(&format!(
            "SELECT c.name, CASE WHEN ty.is_user_defined = 1 THEN QUOTENAME(SCHEMA_NAME(ty.schema_id)) + '.' + QUOTENAME(ty.name) ELSE ty.name END + CASE WHEN ty.is_user_defined = 1 THEN '' WHEN ty.name IN ('varchar', 'char', 'varbinary', 'binary') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length AS varchar(10)) END + ')' WHEN ty.name IN ('nvarchar', 'nchar') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length / 2 AS varchar(10)) END + ')' WHEN ty.name IN ('decimal', 'numeric') THEN '(' + CAST(c.precision AS varchar(10)) + ',' + CAST(c.scale AS varchar(10)) + ')' WHEN ty.name IN ('datetime2', 'time', 'datetimeoffset') THEN '(' + CAST(c.scale AS varchar(10)) + ')' ELSE '' END, CAST(c.is_nullable AS int), dc.definition, dc.name, CASE WHEN ic.object_id IS NOT NULL THEN CAST(ic.seed_value AS nvarchar(40)) + ',' + CAST(ic.increment_value AS nvarchar(40)) END, cc.definition FROM {db}.sys.columns c JOIN {db}.sys.types ty ON ty.user_type_id = c.user_type_id LEFT JOIN {db}.sys.default_constraints dc ON dc.parent_object_id = c.object_id AND dc.parent_column_id = c.column_id LEFT JOIN {db}.sys.identity_columns ic ON ic.object_id = c.object_id AND ic.column_id = c.column_id LEFT JOIN {db}.sys.computed_columns cc ON cc.object_id = c.object_id AND cc.column_id = c.column_id WHERE c.object_id = OBJECT_ID(@P1) ORDER BY c.column_id"
        ), &[qualified]).await?;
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
                    let mut cells = cells.into_iter();
                    let mut next = || cells.next().flatten();
                    let name = next().unwrap_or_default();
                    TableColumn {
                        original: Some(name.clone()),
                        name,
                        data_type: next().unwrap_or_default(),
                        nullable: next().as_deref() == Some("1"),
                        default: next(),
                        default_name: next(),
                        identity: next(),
                        computed: next(),
                    }
                })
                .collect(),
            ..Default::default()
        };
        let key = self.rows(&format!(
            "SELECT kc.name, col.name, i.type_desc FROM {db}.sys.key_constraints kc JOIN {db}.sys.indexes i ON i.object_id = kc.parent_object_id AND i.index_id = kc.unique_index_id JOIN {db}.sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id JOIN {db}.sys.columns col ON col.object_id = ic.object_id AND col.column_id = ic.column_id WHERE kc.parent_object_id = OBJECT_ID(@P1) AND kc.type = 'PK' ORDER BY ic.key_ordinal"
        ), &[qualified]).await?;
        for row in key {
            let mut cells = row.into_iter();
            design.primary_key_name = cells.next().flatten();
            design.primary_key.extend(cells.next().flatten());
            design.primary_key_kind = cells.next().flatten().unwrap_or_default();
        }
        let indexes = self.rows(&format!(
            "SELECT i.name, CAST(i.is_unique AS int), i.type_desc, c.name, CAST(ic.is_descending_key AS int), CAST(ic.is_included_column AS int), i.filter_definition FROM {db}.sys.indexes i JOIN {db}.sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id JOIN {db}.sys.columns c ON c.object_id = ic.object_id AND c.column_id = ic.column_id WHERE i.object_id = OBJECT_ID(@P1) AND i.is_primary_key = 0 AND i.is_unique_constraint = 0 AND i.type IN (1, 2) AND i.is_hypothetical = 0 ORDER BY i.name, ic.is_included_column, ic.key_ordinal, ic.index_column_id"
        ), &[qualified]).await?;
        for row in indexes {
            let cell = |i: usize| row.get(i).cloned().flatten().unwrap_or_default();
            let name = cell(0);
            if design.indexes.last().is_none_or(|last| last.name != name) {
                design.indexes.push(TableIndex {
                    name,
                    unique: cell(1) == "1",
                    kind: cell(2),
                    filter: row.get(6).cloned().flatten(),
                    ..Default::default()
                });
            }
            let index = design.indexes.last_mut().expect("pushed above");
            if cell(5) == "1" {
                index.included.push(cell(3));
            } else {
                index.keys.push((cell(3), cell(4) == "1"));
            }
        }
        Ok(design)
    }
    /// The table's other constraints and its indexes, each as the statement that makes it.
    async fn table_extras(&mut self, place: &Place, qualified: &str) -> Result<Vec<String>> {
        let db = bracket(&place.database);
        let table = format!("{}.{}", bracket(&place.schema), bracket(&place.name));
        let grouped = |rows: Vec<Vec<Option<String>>>| {
            let mut groups: Vec<(String, Vec<Vec<Option<String>>>)> = Vec::new();
            for row in rows {
                let name = row.first().cloned().flatten().unwrap_or_default();
                match groups.last_mut() {
                    Some((last, rows)) if *last == name => rows.push(row),
                    _ => groups.push((name, vec![row])),
                }
            }
            groups
        };
        let cell =
            |row: &Vec<Option<String>>, i: usize| row.get(i).cloned().flatten().unwrap_or_default();
        let mut extras = Vec::new();
        let unique = self.rows(&format!(
            "SELECT kc.name, col.name, i.type_desc FROM {db}.sys.key_constraints kc JOIN {db}.sys.indexes i ON i.object_id = kc.parent_object_id AND i.index_id = kc.unique_index_id JOIN {db}.sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id JOIN {db}.sys.columns col ON col.object_id = ic.object_id AND col.column_id = ic.column_id WHERE kc.parent_object_id = OBJECT_ID(@P1) AND kc.type = 'UQ' ORDER BY kc.name, ic.key_ordinal"
        ), &[qualified]).await?;
        for (name, rows) in grouped(unique) {
            extras.push(format!(
                "ALTER TABLE {table} ADD CONSTRAINT {} UNIQUE {} ({});",
                bracket(&name),
                cell(&rows[0], 2),
                rows.iter()
                    .map(|r| bracket(&cell(r, 1)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let checks = self.rows(&format!(
            "SELECT name, definition FROM {db}.sys.check_constraints WHERE parent_object_id = OBJECT_ID(@P1) ORDER BY name"
        ), &[qualified]).await?;
        for row in checks {
            extras.push(format!(
                "ALTER TABLE {table} ADD CONSTRAINT {} CHECK {};",
                bracket(&cell(&row, 0)),
                cell(&row, 1)
            ));
        }
        let keys = self.rows(&format!(
            "SELECT fk.name, pc.name, rs.name, rt.name, rc.name, fk.delete_referential_action_desc, fk.update_referential_action_desc FROM {db}.sys.foreign_keys fk JOIN {db}.sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id JOIN {db}.sys.columns pc ON pc.object_id = fkc.parent_object_id AND pc.column_id = fkc.parent_column_id JOIN {db}.sys.columns rc ON rc.object_id = fkc.referenced_object_id AND rc.column_id = fkc.referenced_column_id JOIN {db}.sys.objects rt ON rt.object_id = fk.referenced_object_id JOIN {db}.sys.schemas rs ON rs.schema_id = rt.schema_id WHERE fk.parent_object_id = OBJECT_ID(@P1) ORDER BY fk.name, fkc.constraint_column_id"
        ), &[qualified]).await?;
        for (name, rows) in grouped(keys) {
            let first = &rows[0];
            let mut line = format!(
                "ALTER TABLE {table} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {}.{} ({})",
                bracket(&name),
                rows.iter()
                    .map(|r| bracket(&cell(r, 1)))
                    .collect::<Vec<_>>()
                    .join(", "),
                bracket(&cell(first, 2)),
                bracket(&cell(first, 3)),
                rows.iter()
                    .map(|r| bracket(&cell(r, 4)))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for (when, at) in [("DELETE", 5), ("UPDATE", 6)] {
                let action = cell(first, at);
                if !action.is_empty() && action != "NO_ACTION" {
                    line.push_str(&format!(" ON {when} {}", action.replace('_', " ")));
                }
            }
            line.push(';');
            extras.push(line);
        }
        Ok(extras)
    }
    /// Runs a change in one transaction, kept only if every statement succeeds. A code object's
    /// definition runs in its own database, and the database in use is chosen again after.
    pub async fn apply(
        &mut self,
        database: &str,
        statements: &[String],
        in_database: bool,
    ) -> Result<()> {
        if self.read_only {
            return Err("This session is read-only: its objects are not changed.".into());
        }
        // A transaction someone began with a query would be ended by this one's rollback.
        if self
            .one("SELECT CAST(@@TRANCOUNT AS nvarchar(10))")
            .await
            .ok()
            .flatten()
            .as_deref()
            != Some("0")
        {
            return Err(
                "A transaction is open on this connection: commit or roll it back first.".into(),
            );
        }
        let previous = self.database.clone();
        let switch = in_database && !previous.eq_ignore_ascii_case(database);
        self.execute("BEGIN TRANSACTION").await?;
        let mut failed = None;
        if switch {
            if let Err(error) = self.execute(&format!("USE {}", bracket(database))).await {
                failed = Some(error);
            }
        }
        if failed.is_none() {
            for statement in statements {
                if let Err(error) = self.execute(statement).await {
                    let shown: String = statement.chars().take(400).collect();
                    failed = Some(format!("{error}\nWhile running: {shown}"));
                    break;
                }
            }
        }
        if failed.is_none() {
            if let Err(error) = self.execute("COMMIT TRANSACTION").await {
                failed = Some(error);
            }
        }
        if failed.is_some() {
            let _ = self
                .execute("IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION")
                .await;
        }
        if switch && !previous.is_empty() {
            let _ = self.execute(&format!("USE {}", bracket(&previous))).await;
        }
        match failed {
            Some(error) => Err(format!(
                "Nothing was changed: SQL Server refused it. {error}"
            )),
            None => Ok(()),
        }
    }
    pub async fn execute(&mut self, sql: &str) -> Result<()> {
        self.client
            .simple_query(sql)
            .await
            .map_err(|e| e.to_string())?
            .into_results()
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    pub async fn use_database(&mut self, name: &str) -> Result<()> {
        self.execute(&format!("USE {}", bracket(name))).await?;
        self.database = name.into();
        Ok(())
    }
    pub async fn query(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        if self.read_only && super::sql::changes_data("sqlserver", sql) {
            return Err("This session is read-only, and this script may change data. SQL Server has no read-only session, so LinXTerm runs only what it reads as reading.".into());
        }
        if self.read_only {
            return self.undone(shared, sql, out).await;
        }
        self.stream(shared, sql, out).await
    }
    /// Runs a script in a transaction that is then rolled back.
    async fn undone(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        self.execute("BEGIN TRANSACTION").await?;
        let outcome = self.stream(shared, sql, out).await;
        let _ = self
            .execute("IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION")
            .await;
        outcome
    }
    /// Runs a script that is only to read: undone after, unless a transaction is open that must stay.
    pub async fn query_reading(
        &mut self,
        shared: &Shared,
        sql: &str,
        out: &mut Collector,
    ) -> Result<()> {
        let open = self
            .one("SELECT CAST(@@TRANCOUNT AS nvarchar(10))")
            .await
            .map_err(|e| e.to_string())?;
        if open.as_deref() == Some("0") {
            self.undone(shared, sql, out).await
        } else {
            self.stream(shared, sql, out).await
        }
    }
    async fn stream(&mut self, shared: &Shared, sql: &str, out: &mut Collector) -> Result<()> {
        shared.set_canceller(Some(super::Canceller::Signal));
        // The library waits for the first result before it hands the stream over, so that wait
        // is stopped too. Whatever happens, the stream is gone before the connection is used again.
        let ended: Result<Option<bool>> = {
            let started = tokio::select! {
                started = self.client.simple_query(sql) => Some(started),
                _ = shared.cancel_requested() => None,
            };
            match started {
                Some(Err(error)) => Err(error.to_string()),
                Some(Ok(stream)) => read(shared, stream, out).await,
                None => Ok(Some(true)),
            }
        };
        match ended? {
            // A person's stop, or more rows than are kept: SQL Server is told to stop.
            Some(by_person) => {
                let _ = self.client.cancel_query().await;
                if by_person {
                    Err("Stopped.".into())
                } else {
                    Ok(())
                }
            }
            None => Ok(()),
        }
    }
}

/// Reads a running query's results: None when they all came, Some(true) when a person stopped
/// it, Some(false) when more rows came than are kept.
async fn read(
    shared: &Shared,
    mut stream: tiberius::QueryStream<'_>,
    out: &mut Collector,
) -> Result<Option<bool>> {
    let mut stopped = None;
    let mut keeping = true;
    loop {
        let item = tokio::select! {
            item = stream.try_next() => item,
            _ = shared.cancel_requested() => { stopped = Some(true); break; }
        };
        match item {
            Ok(Some(QueryItem::Metadata(meta))) => {
                out.begin(
                    meta.columns()
                        .iter()
                        .map(|c| Column {
                            name: c.name().to_string(),
                            kind: format!("{:?}", c.column_type()),
                        })
                        .collect(),
                )?;
                keeping = true;
            }
            Ok(Some(QueryItem::Row(row))) => {
                if keeping {
                    keeping = out.row(row.into_iter().map(text).collect());
                    if !keeping {
                        // The rest is not kept; the server is asked to stop sending it.
                        stopped = Some(false);
                        break;
                    }
                }
            }
            Ok(None) => break,
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(stopped)
}
