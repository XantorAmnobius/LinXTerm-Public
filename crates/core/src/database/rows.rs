//! Editing a table's rows in the results grid. A table opened for editing is read
//! with its primary key; each changed, added or removed row becomes one statement that names the row
//! by that key, and each must change exactly one row. The statements run in the tab's transaction,
//! after a savepoint, so that a row that changed or went since it was read undoes the whole edit and
//! nothing else; the person commits or rolls back as for any script. A table without a primary key
//! is not edited: no statement could name one row of it for certain.
use super::objects::{bracket, Place, TableDesign};
use super::Result;
use serde::{Deserialize, Serialize};

/// The most rows one edit may change.
pub const MOST_EDITS: usize = 500;

/// One row's change, as the grid sends it. Values are text as the grid shows them; None is NULL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RowEdit {
    /// The row whose key columns had these values when read, its changed columns set.
    Update {
        key: Vec<Option<String>>,
        set: Vec<(String, Option<String>)>,
    },
    /// A new row with these columns; the rest take their defaults.
    Insert {
        values: Vec<(String, Option<String>)>,
    },
    /// The row whose key columns had these values when read.
    Delete { key: Vec<Option<String>> },
}

/// A name as the engine quotes it.
pub fn ident(engine: &str, name: &str) -> String {
    match engine {
        "sqlserver" => bracket(name),
        "mysql" => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// The table as the engine names it from the database the tab works in.
pub fn table_name(engine: &str, place: &Place) -> String {
    let name = ident(engine, &place.name);
    match engine {
        "sqlserver" => format!(
            "{}.{}.{name}",
            ident(engine, &place.database),
            ident(engine, &place.schema)
        ),
        "postgresql" | "oracle" => format!("{}.{name}", ident(engine, &place.schema)),
        "mysql" | "sqlite" if !place.database.is_empty() => {
            format!("{}.{name}", ident(engine, &place.database))
        }
        _ => name,
    }
}

/// A value as a literal: text in quotes, which every engine turns into the column's type.
fn literal(engine: &str, value: &Option<String>) -> Result<String> {
    let Some(text) = value else {
        return Ok("NULL".into());
    };
    if text.contains('\0') {
        return Err("A value cannot hold a NUL character.".into());
    }
    let quoted = text.replace('\'', "''");
    Ok(match engine {
        "sqlserver" => format!("N'{quoted}'"),
        // MySQL also treats a backslash as an escape inside quotes, unless told otherwise.
        "mysql" => format!("'{}'", quoted.replace('\\', "\\\\")),
        // PostgreSQL does so only where a server is set to; written this way, it reads the same on all.
        "postgresql" if text.contains('\\') => {
            format!("E'{}'", quoted.replace('\\', "\\\\"))
        }
        _ => format!("'{quoted}'"),
    })
}

fn column<'a>(design: &'a TableDesign, name: &str) -> Result<&'a super::objects::TableColumn> {
    design
        .columns
        .iter()
        .find(|c| c.name == name)
        .ok_or_else(|| format!("The table has no column {name}."))
}

fn key_condition(engine: &str, design: &TableDesign, key: &[Option<String>]) -> Result<String> {
    if key.len() != design.primary_key.len() {
        return Err("A row's key does not match the table's primary key.".into());
    }
    let parts = design
        .primary_key
        .iter()
        .zip(key)
        .map(|(name, value)| {
            Ok(match value {
                None => format!("{} IS NULL", ident(engine, name)),
                Some(_) => format!("{} = {}", ident(engine, name), literal(engine, value)?),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(parts.join(" AND "))
}

/// The statement that reads the table for editing: every column, in the key's order, at most `limit`
/// rows.
pub fn select_rows(
    engine: &str,
    place: &Place,
    design: &TableDesign,
    limit: usize,
) -> Result<String> {
    if design.primary_key.is_empty() {
        return Err(no_key());
    }
    let columns = design
        .columns
        .iter()
        .map(|c| ident(engine, &c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let order = design
        .primary_key
        .iter()
        .map(|k| ident(engine, k))
        .collect::<Vec<_>>()
        .join(", ");
    let table = table_name(engine, place);
    Ok(match engine {
        "sqlserver" => format!("SELECT TOP ({limit}) {columns} FROM {table} ORDER BY {order}"),
        "oracle" => {
            format!("SELECT {columns} FROM {table} ORDER BY {order} FETCH FIRST {limit} ROWS ONLY")
        }
        _ => format!("SELECT {columns} FROM {table} ORDER BY {order} LIMIT {limit}"),
    })
}

fn no_key() -> String {
    "This table has no primary key, so its rows cannot be named one by one: change them with a script instead.".into()
}

/// The statements for the grid's edits, in order. Identity and computed columns are not written.
pub fn plan_rows(
    engine: &str,
    place: &Place,
    design: &TableDesign,
    edits: &[RowEdit],
) -> Result<Vec<String>> {
    if design.primary_key.is_empty() {
        return Err(no_key());
    }
    if edits.is_empty() {
        return Err("Nothing in the grid has changed.".into());
    }
    if edits.len() > MOST_EDITS {
        return Err(format!("Change at most {MOST_EDITS} rows at once."));
    }
    let table = table_name(engine, place);
    let writable = |name: &str| -> Result<()> {
        let c = column(design, name)?;
        if c.computed.is_some() {
            return Err(format!(
                "{name} is computed by the server: it cannot be written."
            ));
        }
        Ok(())
    };
    edits
        .iter()
        .map(|edit| match edit {
            RowEdit::Update { key, set } => {
                if set.is_empty() {
                    return Err("A changed row has no changed column.".into());
                }
                let mut assignments = Vec::new();
                for (name, value) in set {
                    writable(name)?;
                    if column(design, name)?.identity.is_some() {
                        return Err(format!(
                            "{name} is numbered by the server: it cannot be changed."
                        ));
                    }
                    if !column(design, name)?.nullable && value.is_none() {
                        return Err(format!("{name} cannot be empty (NULL)."));
                    }
                    assignments.push(format!(
                        "{} = {}",
                        ident(engine, name),
                        literal(engine, value)?
                    ));
                }
                Ok(format!(
                    "UPDATE {table} SET {} WHERE {}",
                    assignments.join(", "),
                    key_condition(engine, design, key)?
                ))
            }
            RowEdit::Insert { values } => {
                let mut names = Vec::new();
                let mut literals = Vec::new();
                for (name, value) in values {
                    writable(name)?;
                    // A numbered column left empty is numbered by the server.
                    if column(design, name)?.identity.is_some() && value.is_none() {
                        continue;
                    }
                    names.push(ident(engine, name));
                    literals.push(literal(engine, value)?);
                }
                Ok(if names.is_empty() {
                    match engine {
                        "mysql" => format!("INSERT INTO {table} () VALUES ()"),
                        _ => format!("INSERT INTO {table} DEFAULT VALUES"),
                    }
                } else {
                    format!(
                        "INSERT INTO {table} ({}) VALUES ({})",
                        names.join(", "),
                        literals.join(", ")
                    )
                })
            }
            RowEdit::Delete { key } => Ok(format!(
                "DELETE FROM {table} WHERE {}",
                key_condition(engine, design, key)?
            )),
        })
        .collect()
}

/// The savepoint the edit starts with, and the statement that goes back to it.
pub fn savepoint(engine: &str) -> (&'static str, &'static str) {
    match engine {
        "sqlserver" => (
            "SAVE TRANSACTION linxterm_rows",
            "ROLLBACK TRANSACTION linxterm_rows",
        ),
        _ => (
            "SAVEPOINT linxterm_rows",
            "ROLLBACK TO SAVEPOINT linxterm_rows",
        ),
    }
}
