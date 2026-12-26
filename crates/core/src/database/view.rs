//! A result as the grid shows it: its rows filtered and sorted, and the result written out as CSV,
//! tab-separated text or JSON. Only what was kept of a result is used; nothing is asked of the
//! server again.
use super::ResultSet;
use std::cmp::Ordering;

/// The rows of `set` to show, in order: those with `filter` in any cell (any case), sorted by a
/// column when one is chosen. NULL sorts first; numbers sort as numbers.
pub fn rows(set: &ResultSet, sort: Option<(usize, bool)>, filter: &str) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    let mut chosen: Vec<usize> = (0..set.rows.len())
        .filter(|&i| {
            needle.is_empty()
                || set.rows[i].iter().any(|c| {
                    c.as_deref()
                        .unwrap_or("NULL")
                        .to_lowercase()
                        .contains(&needle)
                })
        })
        .collect();
    if let Some((column, descending)) = sort.filter(|(c, _)| *c < set.columns.len()) {
        chosen.sort_by(|&a, &b| {
            let order = compare(
                set.rows[a].get(column).and_then(|c| c.as_deref()),
                set.rows[b].get(column).and_then(|c| c.as_deref()),
            );
            if descending {
                order.reverse()
            } else {
                order
            }
        });
    }
    chosen
}

fn compare(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, _) => Ordering::Less,
        (_, None) => Ordering::Greater,
        (Some(a), Some(b)) => match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => a
                .to_lowercase()
                .cmp(&b.to_lowercase())
                .then_with(|| a.cmp(b)),
        },
    }
}

/// The ways a result is written out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Tab,
    Json,
}

impl Format {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "csv" => Some(Self::Csv),
            "tsv" | "tab" => Some(Self::Tab),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) || text.starts_with(' ') || text.ends_with(' ') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn tab_field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// `which` rows of `set` (all of them when None), with or without the column names, as text.
/// A CSV for a spreadsheet starts with a byte-order mark when `for_file`, so that it is read as
/// UTF-8. NULL is empty in CSV and tab-separated text, and null in JSON.
pub fn write(
    set: &ResultSet,
    which: Option<&[usize]>,
    format: Format,
    headers: bool,
    for_file: bool,
) -> String {
    let all: Vec<usize>;
    let which = match which {
        Some(which) => which,
        None => {
            all = (0..set.rows.len()).collect();
            &all
        }
    };
    let names: Vec<&str> = set.columns.iter().map(|c| c.name.as_str()).collect();
    match format {
        Format::Json => {
            let rows: Vec<serde_json::Value> = which
                .iter()
                .filter_map(|&i| set.rows.get(i))
                .map(|row| {
                    let mut object = serde_json::Map::new();
                    for (k, name) in names.iter().enumerate() {
                        let mut key = name.to_string();
                        // Two columns may share a name; the later ones are numbered.
                        let mut n = 2;
                        while object.contains_key(&key) {
                            key = format!("{name}_{n}");
                            n += 1;
                        }
                        object.insert(
                            key,
                            row.get(k)
                                .cloned()
                                .flatten()
                                .map_or(serde_json::Value::Null, serde_json::Value::String),
                        );
                    }
                    serde_json::Value::Object(object)
                })
                .collect();
            serde_json::to_string_pretty(&rows).unwrap_or_default()
        }
        Format::Csv | Format::Tab => {
            let field = |text: &str| {
                if format == Format::Csv {
                    csv_field(text)
                } else {
                    tab_field(text)
                }
            };
            let separator = if format == Format::Csv { "," } else { "\t" };
            let newline = if format == Format::Csv { "\r\n" } else { "\n" };
            let mut out = String::new();
            if for_file && format == Format::Csv {
                out.push('\u{feff}');
            }
            if headers {
                out.push_str(
                    &names
                        .iter()
                        .map(|n| field(n))
                        .collect::<Vec<_>>()
                        .join(separator),
                );
                out.push_str(newline);
            }
            for row in which.iter().filter_map(|&i| set.rows.get(i)) {
                let cells: Vec<String> = row
                    .iter()
                    .map(|c| field(c.as_deref().unwrap_or("")))
                    .collect();
                out.push_str(&cells.join(separator));
                out.push_str(newline);
            }
            out
        }
    }
}
