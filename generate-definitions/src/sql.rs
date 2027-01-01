//! Reader for the PostgreSQL scripts of the EPSG Dataset.
//!
//! It understands just enough SQL for these files: `CREATE TABLE`, for the order
//! of the columns, and `INSERT INTO ... VALUES`. It skips everything else.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// The rows of some tables, by table name.
pub(crate) struct Database(HashMap<&'static str, Vec<Row>>);

/// The values of a row that are not NULL, by column name.
pub(crate) struct Row(HashMap<String, String>);

impl Row {
    pub(crate) fn get(&self, column: &str) -> Option<&str> {
        self.0.get(column).map(String::as_str)
    }

    /// The text of a column that must have a value.
    pub(crate) fn text(&self, column: &str) -> &str {
        self.get(column)
            .unwrap_or_else(|| panic!("no value for {column}: {:?}", self.0))
    }

    /// The number in a column that must have one.
    pub(crate) fn number<T: std::str::FromStr>(&self, column: &str) -> T {
        let text = self.text(column);
        text.parse()
            .unwrap_or_else(|_| panic!("{column} is not such a number: {text:?}"))
    }
}

impl Database {
    /// Read `tables` from all `.sql` files in a directory.
    ///
    /// # Panics
    ///
    /// Panics if a table is missing or empty.
    pub(crate) fn read(directory: &Path, tables: &[&'static str]) -> Self {
        let mut script = String::new();
        let mut files: Vec<_> = fs::read_dir(directory)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", directory.display()))
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
            })
            .collect();
        files.sort();
        for path in &files {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
            script.push_str(text.trim_start_matches('\u{feff}'));
            script.push_str("\n;\n");
        }

        // The file with the rows can come before the one with the columns.
        let tokens = tokenize(&script);
        let statements: Vec<&[Token]> = tokens.split(|t| *t == Token::Symbol(';')).collect();
        let mut columns: HashMap<&str, Vec<String>> = HashMap::new();
        for statement in &statements {
            if let Some((name, rest)) = after_keywords(statement, &["CREATE", "TABLE"])
                && let Some(table) = tables.iter().find(|table| **table == name)
            {
                columns.insert(table, created_columns(rest));
            }
        }
        let mut rows: HashMap<&'static str, Vec<Row>> = HashMap::new();
        for statement in &statements {
            if let Some((name, rest)) = after_keywords(statement, &["INSERT", "INTO"])
                && let Some(table) = tables.iter().find(|table| **table == name)
            {
                let columns = columns.get(table).map(Vec::as_slice);
                rows.entry(table)
                    .or_default()
                    .extend(inserted_rows(columns, rest));
            }
        }
        for table in tables {
            assert!(
                rows.contains_key(table),
                "{} has no .sql file with rows for {table}",
                directory.display()
            );
        }
        Database(rows)
    }

    pub(crate) fn rows(&self, table: &str) -> &[Row] {
        &self.0[table]
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// A keyword, a name, or a number.
    Word(String),
    /// The content of a string literal.
    Text(String),
    Symbol(char),
}

impl Token {
    fn is_keyword(&self, keyword: &str) -> bool {
        matches!(self, Token::Word(word) if word.eq_ignore_ascii_case(keyword))
    }

    /// A table or column name, in lower case and without quotes or a schema.
    fn name(&self) -> String {
        let Token::Word(word) = self else {
            panic!("expected a name, found {self:?}");
        };
        let word = word.replace('"', "").to_ascii_lowercase();
        word.rsplit('.').next().unwrap().to_string()
    }
}

fn tokenize(sql: &str) -> Vec<Token> {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '"' | '+' | '-');
    let mut tokens = Vec::new();
    let mut rest = sql.trim_start();
    while let Some(first) = rest.chars().next() {
        if rest.starts_with("--") {
            rest = rest.split_once('\n').map_or("", |(_, after)| after);
        } else if rest.starts_with("/*") {
            rest = rest.split_once("*/").expect("unterminated comment").1;
        } else if let Some(mut after) = rest.strip_prefix('\'') {
            let mut text = String::new();
            loop {
                let (part, next) = after.split_once('\'').expect("unterminated string");
                text.push_str(part);
                // A doubled quote stands for one.
                let Some(next) = next.strip_prefix('\'') else {
                    rest = next;
                    break;
                };
                text.push('\'');
                after = next;
            }
            tokens.push(Token::Text(text));
        } else if is_word(first) {
            let (word, after) = rest.split_at(rest.find(|c| !is_word(c)).unwrap_or(rest.len()));
            tokens.push(Token::Word(word.to_string()));
            rest = after;
        } else {
            tokens.push(Token::Symbol(first));
            rest = &rest[first.len_utf8()..];
        }
        rest = rest.trim_start();
    }
    tokens
}

/// The table name after some keywords, and the tokens after that.
fn after_keywords<'a>(statement: &'a [Token], keywords: &[&str]) -> Option<(String, &'a [Token])> {
    let (start, rest) = statement.split_at_checked(keywords.len())?;
    let matches = start
        .iter()
        .zip(keywords)
        .all(|(token, k)| token.is_keyword(k));
    let (name, rest) = rest.split_first()?;
    (matches && matches!(name, Token::Word(_))).then(|| (name.name(), rest))
}

/// Split a parenthesized list at its commas. Returns the tokens after it, too.
fn parse_list(tokens: &[Token]) -> (Vec<&[Token]>, &[Token]) {
    assert_eq!(tokens.first(), Some(&Token::Symbol('(')), "expected a list");
    let (mut items, mut depth, mut start) = (Vec::new(), 0, 1);
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Token::Symbol('(') => depth += 1,
            Token::Symbol(',') if depth == 1 => {
                items.push(&tokens[start..i]);
                start = i + 1;
            }
            Token::Symbol(')') => {
                depth -= 1;
                if depth == 0 {
                    items.push(&tokens[start..i]);
                    return (items, &tokens[i + 1..]);
                }
            }
            _ => {}
        }
    }
    panic!("unterminated list: {:?}", &tokens[..tokens.len().min(20)]);
}

fn created_columns(tokens: &[Token]) -> Vec<String> {
    let is_constraint = |token: &Token| {
        ["CONSTRAINT", "PRIMARY", "FOREIGN", "UNIQUE", "CHECK"]
            .iter()
            .any(|keyword| token.is_keyword(keyword))
    };
    let (items, _) = parse_list(tokens);
    items
        .iter()
        .filter_map(|item| item.first())
        .filter(|token| !is_constraint(token))
        .map(Token::name)
        .collect()
}

/// The rows of `[(columns)] VALUES (...), ...`.
fn inserted_rows(columns: Option<&[String]>, mut tokens: &[Token]) -> Vec<Row> {
    let mut named = None;
    if tokens.first() == Some(&Token::Symbol('(')) {
        let (items, rest) = parse_list(tokens);
        named = Some(items.iter().map(|item| item[0].name()).collect::<Vec<_>>());
        tokens = rest;
    }
    let columns = named
        .as_deref()
        .or(columns)
        .expect("a CREATE TABLE for every table with rows");

    let (values, mut tokens) = tokens.split_first().expect("VALUES");
    assert!(values.is_keyword("VALUES"), "expected VALUES: {values:?}");
    let mut rows = Vec::new();
    loop {
        let (items, rest) = parse_list(tokens);
        assert_eq!(items.len(), columns.len(), "{columns:?}\n{items:?}");
        let values = items.iter().map(|item| match item {
            [token] if token.is_keyword("NULL") => None,
            [Token::Word(text) | Token::Text(text)] => Some(text.clone()),
            _ => panic!("not a plain value: {item:?}"),
        });
        rows.push(Row(columns
            .iter()
            .cloned()
            .zip(values)
            .filter_map(|(column, value)| Some((column, value?)))
            .collect()));
        match rest.split_first() {
            Some((Token::Symbol(','), rest)) => tokens = rest,
            None => return rows,
            Some((other, _)) => panic!("unexpected {other:?} after a row"),
        }
    }
}
