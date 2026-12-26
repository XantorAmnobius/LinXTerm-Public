//! Reading a script just enough to tell whether it may change anything: for the warning before a
//! change on a Production session, and for agents that may only read. It errs towards "may change":
//! a statement it does not know counts as a change. Engines disagree about what is a comment, a
//! quote or the end of a statement, so a script is read as its own engine reads it;
//! where a setting of the server decides, it is read each way and the strictest answer counts.
//! An agent's script that is only to read also runs with the server told to refuse changes, where
//! the engine can do that: see `Live::query_reading`.

/// How an engine reads a script.
#[derive(Clone, Copy, Default)]
struct Dialect {
    /// `#` starts a comment.
    hash: bool,
    /// `--` starts a comment only with a space or the line's end after it.
    dash_space: bool,
    /// A carriage return alone ends a `--` comment too.
    return_ends: bool,
    /// `/*! … */` is code on some versions.
    conditional: bool,
    /// Comments can hold comments.
    nested: bool,
    /// A backslash escapes the character after it in '…', and in "…".
    backslash: bool,
    double_backslash: bool,
    /// `…` quotes a name.
    backtick: bool,
    /// […] quotes a name; ]] stands for ] where `bracket_pairs`.
    brackets: bool,
    bracket_pairs: bool,
    /// PostgreSQL's $tag$ … $tag$ and E'…'.
    dollar: bool,
    /// Oracle's q'[…]'.
    q_quotes: bool,
    /// One statement can follow another with no semicolon between them.
    loose: bool,
}

/// The ways `engine` may read a script; every way of every engine for one that is not known.
fn dialects(engine: &str) -> Vec<Dialect> {
    let none = Dialect::default();
    match super::protocol(engine) {
        "postgresql" => {
            let usual = Dialect {
                return_ends: true,
                nested: true,
                dollar: true,
                ..none
            };
            // With standard_conforming_strings off.
            let older = Dialect {
                backslash: true,
                ..usual
            };
            vec![usual, older]
        }
        "mysql" => {
            let usual = Dialect {
                hash: true,
                dash_space: true,
                conditional: true,
                backslash: true,
                double_backslash: true,
                backtick: true,
                ..none
            };
            // With ANSI_QUOTES, and with NO_BACKSLASH_ESCAPES.
            let names = Dialect {
                double_backslash: false,
                ..usual
            };
            let plain = Dialect {
                backslash: false,
                ..names
            };
            vec![usual, names, plain]
        }
        "sqlite" => vec![Dialect {
            backtick: true,
            brackets: true,
            ..none
        }],
        "sqlserver" => [false, true]
            .map(|return_ends| Dialect {
                return_ends,
                nested: true,
                brackets: true,
                bracket_pairs: true,
                loose: true,
                ..none
            })
            .to_vec(),
        "oracle" => [false, true]
            .map(|return_ends| Dialect {
                return_ends,
                q_quotes: true,
                loose: true,
                ..none
            })
            .to_vec(),
        _ => ["postgresql", "mysql", "sqlite", "sqlserver", "oracle"]
            .iter()
            .flat_map(|engine| dialects(engine))
            .collect(),
    }
}

/// Stands for a comment that is code on some versions of the server.
const CONDITIONAL: &str = "/*!";

/// The statements of a script, split at semicolons outside quotes and comments, each as its words
/// in upper case (quoted text and comments left out, quoted names in quotes).
fn statements(sql: &str, dialect: Dialect) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let chars: Vec<char> = sql.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let part = |c: char| {
        c.is_alphanumeric() || c == '_' || (dialect.dollar && (c == '$' || !c.is_ascii()))
    };
    let flush = |word: &mut String, words: &mut Vec<String>| {
        if !word.is_empty() {
            words.push(std::mem::take(word).to_uppercase());
        }
    };
    let line_end = |mut i: usize| {
        while at(i).is_some_and(|c| c != '\n' && !(dialect.return_ends && c == '\r')) {
            i += 1;
        }
        i
    };
    let mut i = 0;
    while let Some(c) = at(i) {
        let next = at(i + 1);
        match c {
            '-' if next == Some('-')
                && (!dialect.dash_space
                    || at(i + 2).is_none_or(|c| c.is_whitespace() || c.is_control())) =>
            {
                flush(&mut word, &mut words);
                i = line_end(i);
            }
            '#' if dialect.hash => {
                flush(&mut word, &mut words);
                i = line_end(i);
            }
            '/' if next == Some('*') => {
                flush(&mut word, &mut words);
                if dialect.conditional
                    && (at(i + 2) == Some('!')
                        || (at(i + 2) == Some('M') && at(i + 3) == Some('!')))
                {
                    words.push(CONDITIONAL.into());
                }
                let mut depth = 1;
                i += 2;
                while depth > 0 && i < chars.len() {
                    if at(i) == Some('*') && at(i + 1) == Some('/') {
                        depth -= 1;
                        i += 2;
                    } else if dialect.nested && at(i) == Some('/') && at(i + 1) == Some('*') {
                        depth += 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            '\'' if dialect.q_quotes && ["Q", "NQ"].contains(&word.to_uppercase().as_str()) => {
                word.clear();
                let close = match next {
                    Some('[') => ']',
                    Some('{') => '}',
                    Some('<') => '>',
                    Some('(') => ')',
                    other => other.unwrap_or('\''),
                };
                i += 2;
                while i < chars.len() && !(at(i) == Some(close) && at(i + 1) == Some('\'')) {
                    i += 1;
                }
                i += 1;
            }
            '\'' | '"' | '`' | '['
                if c != '`' && c != '['
                    || c == '`' && dialect.backtick
                    || c == '[' && dialect.brackets =>
            {
                let escaped = dialect.dollar && word.eq_ignore_ascii_case("E");
                let backslash = match c {
                    '\'' => dialect.backslash || escaped,
                    '"' => dialect.double_backslash,
                    _ => false,
                };
                let close = if c == '[' { ']' } else { c };
                let pairs = c != '[' || dialect.bracket_pairs;
                flush(&mut word, &mut words);
                // A quoted name is still a word; a string is not.
                let mut text = String::new();
                i += 1;
                while let Some(inner) = at(i) {
                    if inner == close {
                        if pairs && at(i + 1) == Some(close) {
                            text.push(close);
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    if inner == '\\' && backslash {
                        i += 1;
                    }
                    text.extend(at(i));
                    i += 1;
                }
                if c != '\'' {
                    words.push(format!("\"{}\"", text.to_uppercase()));
                }
            }
            // PostgreSQL's $tag$ … $tag$ quoting, as a function's body uses; within a name it is only a
            // character, and $1 is a value's place.
            '$' if dialect.dollar && word.is_empty() => {
                let mut end = i + 1;
                while at(end).is_some_and(|c| c != '$' && part(c)) {
                    end += 1;
                }
                if at(end) == Some('$') && !next.is_some_and(|c| c.is_ascii_digit()) {
                    let tag = &chars[i..=end];
                    i = end + 1;
                    while i < chars.len() && !chars[i..].starts_with(tag) {
                        i += 1;
                    }
                    i += tag.len() - 1;
                    words.push("$BODY$".into());
                }
            }
            ';' => {
                flush(&mut word, &mut words);
                if !words.is_empty() {
                    all.push(std::mem::take(&mut words));
                }
            }
            c if part(c) => word.push(c),
            '=' | '(' | ')' => {
                flush(&mut word, &mut words);
                words.push(c.to_string());
            }
            _ => flush(&mut word, &mut words),
        }
        i += 1;
    }
    flush(&mut word, &mut words);
    if !words.is_empty() {
        all.push(words);
    }
    all
}

/// First words of statements that change something.
const CHANGING: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "MERGE", "UPSERT", "REPLACE", "TRUNCATE", "DROP", "CREATE",
    "ALTER", "RENAME", "GRANT", "REVOKE", "CALL", "EXEC", "EXECUTE", "COPY", "LOAD", "IMPORT",
    "VACUUM", "REINDEX", "CLUSTER", "COMMENT", "LOCK", "DO",
];
/// Those of them that count anywhere in a statement: they are too seldom names, and mostly cannot be.
const ANYWHERE: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "MERGE", "UPSERT", "REPLACE", "TRUNCATE", "DROP", "CREATE",
    "ALTER", "GRANT", "REVOKE", "EXEC", "EXECUTE",
];
/// SQL Server's others, all words it reserves.
const ANYWHERE_LOOSE: &[&str] = &[
    "DENY",
    "BACKUP",
    "RESTORE",
    "DBCC",
    "KILL",
    "SHUTDOWN",
    "RECONFIGURE",
    "BULK",
    "WRITETEXT",
    "UPDATETEXT",
    "CALL",
    "RENAME",
];
/// Functions of the engines' own that act, though a SELECT calls them.
const ACTING: &[&str] = &[
    "SET_CONFIG",
    "SETVAL",
    "NEXTVAL",
    "DBLINK",
    "DBLINK_EXEC",
    "DBLINK_SEND_QUERY",
    "LO_IMPORT",
    "LO_EXPORT",
    "LO_UNLINK",
    "LO_CREATE",
    "LO_CREAT",
    "LO_FROM_BYTEA",
    "LO_PUT",
    "PG_TERMINATE_BACKEND",
    "PG_CANCEL_BACKEND",
    "PG_RELOAD_CONF",
    "PG_ROTATE_LOGFILE",
    "PG_SWITCH_WAL",
    "PG_PROMOTE",
    "PG_FILE_WRITE",
    "PG_FILE_UNLINK",
    "PG_FILE_RENAME",
    "OPENQUERY",
    "OPENROWSET",
    "OPENDATASOURCE",
    "SYS_EXEC",
    "SYS_EVAL",
    "LOAD_EXTENSION",
    "WRITEFILE",
    "UTL_FILE",
    "UTL_HTTP",
    "UTL_TCP",
    "UTL_SMTP",
    "DBMS_SQL",
    "DBMS_SCHEDULER",
    "DBMS_JOB",
];

/// The words from `ANYWHERE` in a statement after its first, as they stand for a change.
fn inner_changes(words: &[String], loose: bool) -> impl Iterator<Item = &String> {
    words.iter().enumerate().skip(1).filter_map(move |(i, w)| {
        // REPLACE(…), INSERT(…) and TRUNCATE(…) are functions.
        let function = words.get(i + 1).is_some_and(|next| next == "(")
            && ["REPLACE", "INSERT", "TRUNCATE"].contains(&w.as_str());
        let named = ANYWHERE.contains(&w.as_str()) || loose && ANYWHERE_LOOSE.contains(&w.as_str());
        (named && !function).then_some(w)
    })
}

/// Whether one statement may change data, objects or rights.
fn statement_changes(words: &[String], loose: bool) -> bool {
    let Some(first) = words.first() else {
        return false;
    };
    let has = |wanted: &[&str]| words.iter().any(|w| wanted.contains(&w.as_str()));
    if has(&[CONDITIONAL]) || has(ACTING) {
        return true;
    }
    if loose && inner_changes(words, loose).next().is_some() {
        return true;
    }
    let only = |allowed: &[&str]| words.iter().skip(1).all(|w| allowed.contains(&w.as_str()));
    match first.as_str() {
        // SELECT … INTO makes a table (PostgreSQL, SQL Server); FOR UPDATE locks rows.
        "SELECT" | "VALUES" | "TABLE" => {
            has(&["INTO"]) || inner_changes(words, loose).next().is_some()
        }
        "WITH" => words
            .iter()
            .skip(1)
            .any(|w| CHANGING.contains(&w.as_str()) || w == "INTO"),
        // EXPLAIN ANALYZE runs the statement it explains.
        "EXPLAIN" => has(&["ANALYZE", "ANALYSE"]) && (has(CHANGING) || has(&["INTO"])),
        // Where statements need nothing between them, a word that is not known calls a procedure.
        "SHOW" | "DESCRIBE" | "DESC" | "HELP" => loose,
        // A pragma that sets something changes the file; those that only list things do not.
        "PRAGMA" => {
            const LISTING: &[&str] = &[
                "TABLE_INFO",
                "TABLE_XINFO",
                "TABLE_LIST",
                "INDEX_LIST",
                "INDEX_INFO",
                "INDEX_XINFO",
                "FOREIGN_KEY_LIST",
                "FOREIGN_KEY_CHECK",
                "INTEGRITY_CHECK",
                "QUICK_CHECK",
                "FUNCTION_LIST",
                "PRAGMA_LIST",
                "MODULE_LIST",
                "COLLATION_LIST",
                "DATABASE_LIST",
            ];
            // Some act by their name alone.
            has(&[
                "=",
                "OPTIMIZE",
                "WAL_CHECKPOINT",
                "INCREMENTAL_VACUUM",
                "SHRINK_MEMORY",
            ]) || (has(&["("]) && !has(LISTING))
        }
        // Choosing a database or a session's own setting changes no data. A password, the whole
        // server's settings, another role and leaving read-only do.
        "USE" => false,
        "SET" => {
            has(&[
                "PASSWORD",
                "GLOBAL",
                "PERSIST",
                "PERSIST_ONLY",
                "ROLE",
                "AUTHORIZATION",
                "WRITE",
            ]) || words.iter().any(|w| w.contains("READ_ONLY"))
        }
        // Transactions change no data themselves, but in Oracle and SQL Server BEGIN also starts a block.
        "BEGIN" | "START" => !only(&[
            "TRANSACTION",
            "TRAN",
            "WORK",
            "DEFERRED",
            "IMMEDIATE",
            "EXCLUSIVE",
            "CONCURRENT",
            "READ",
            "ONLY",
            "WRITE",
            "ISOLATION",
            "LEVEL",
            "SERIALIZABLE",
            "SNAPSHOT",
            "REPEATABLE",
            "COMMITTED",
            "UNCOMMITTED",
            "NOT",
            "DEFERRABLE",
            "WITH",
            "CONSISTENT",
        ]),
        "COMMIT" | "END" => !only(&[
            "TRANSACTION",
            "TRAN",
            "WORK",
            "AND",
            "NO",
            "CHAIN",
            "RELEASE",
        ]),
        "ROLLBACK" => has(&["PREPARED"]),
        "SAVEPOINT" | "RELEASE" => false,
        _ => true,
    }
}

/// Whether a script may change data, objects or rights: true when any statement may, or when one
/// is not known. `engine` is the session's; an empty one reads it as any engine might.
pub fn changes_data(engine: &str, sql: &str) -> bool {
    dialects(engine).into_iter().any(|d| {
        statements(sql, d)
            .iter()
            .any(|s| statement_changes(s, d.loose))
    })
}

/// Whether an agent needs input permission for a script: one that may change data, and one that begins
/// or ends a transaction, which could keep or undo what a person has not decided about yet.
pub fn needs_input(engine: &str, sql: &str) -> bool {
    const TRANSACTIONS: &[&str] = &[
        "BEGIN",
        "START",
        "COMMIT",
        "END",
        "ROLLBACK",
        "SAVEPOINT",
        "RELEASE",
    ];
    changes_data(engine, sql)
        || dialects(engine).into_iter().any(|d| {
            statements(sql, d).iter().any(|words| {
                words.iter().enumerate().any(|(i, w)| {
                    (i == 0 && TRANSACTIONS.contains(&w.as_str()))
                        || d.loose && ["BEGIN", "COMMIT", "ROLLBACK", "SAVE"].contains(&w.as_str())
                })
            })
        })
}

/// What each statement does, as the approval list's `sql` rules name it: its first word in lower
/// case, and the changing words inside it too, so that `sql delete` also covers `WITH … DELETE`.
pub fn statement_kinds(engine: &str, sql: &str) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    let mut add = |word: &str| {
        let word = word.trim_matches('"').to_lowercase();
        if !kinds.contains(&word) {
            kinds.push(word);
        }
    };
    for dialect in dialects(engine) {
        for words in statements(sql, dialect) {
            let first = words[0].as_str();
            if first != CONDITIONAL {
                add(first);
            }
            if first == "WITH" || first == "EXPLAIN" {
                for word in words.iter().skip(1) {
                    if CHANGING.contains(&word.as_str()) {
                        add(word);
                    }
                }
            }
            // In these the words name rights and events, not what is done now.
            let naming = ["CREATE", "ALTER", "GRANT", "REVOKE", "COMMENT"].contains(&first);
            if dialect.loose || !naming {
                for word in inner_changes(&words, dialect.loose) {
                    add(word);
                }
            }
            // Which parts of it run depends on the server's version: every changing word in it counts.
            if words.iter().any(|w| w == CONDITIONAL) {
                for word in sql.split(|c: char| !c.is_alphanumeric() && c != '_') {
                    if CHANGING.contains(&word.to_uppercase().as_str()) {
                        add(word);
                    }
                }
            }
        }
    }
    kinds
}
