//! Reader for the PostgreSQL scripts of the EPSG Dataset.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use sqlparser::ast::{Expr, ObjectName, SetExpr, Statement, TableObject, UnaryOperator, Value};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::{Parser, ParserError};
use sqlparser::tokenizer::Token;

/// The rows of some tables, by table name.
pub(crate) struct Database(HashMap<String, Vec<Row>>);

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
    /// Panics if a file is not valid SQL, or if a table is missing or empty.
    pub(crate) fn read(directory: &Path, tables: &[&'static str]) -> Self {
        let mut statements = Vec::new();
        for entry in fs::read_dir(directory)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", directory.display()))
        {
            let path = entry.unwrap().path();
            if (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("sql")) {
                let script = fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
                let parsed = parse(&script, tables)
                    .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", path.display()));
                statements.extend(parsed);
            }
        }
        Self::from_statements(&statements, tables)
    }

    /// Collect the rows from what [`parse`] returns for the same `tables`.
    fn from_statements(statements: &[Statement], tables: &[&'static str]) -> Self {
        // The file with the rows can come before the one with the columns.
        let mut created: HashMap<String, Vec<String>> = HashMap::new();
        for statement in statements {
            if let Statement::CreateTable(create) = statement {
                let names = create.columns.iter().map(|c| c.name.value.to_lowercase());
                created.insert(unqualified(&create.name), names.collect());
            }
        }

        let mut rows: HashMap<String, Vec<Row>> = HashMap::new();
        for statement in statements {
            let Statement::Insert(insert) = statement else {
                continue;
            };
            let table = unqualified(table_of(statement).expect("a table name"));
            let named: Vec<String> = insert.columns.iter().map(unqualified).collect();
            let columns = if named.is_empty() {
                (created.get(&table)).unwrap_or_else(|| panic!("no CREATE TABLE for {table}"))
            } else {
                &named
            };
            let Some(SetExpr::Values(values)) = insert.source.as_ref().map(|query| &*query.body)
            else {
                panic!("expected VALUES: {statement}");
            };
            let rows = rows.entry(table).or_default();
            for values in &values.rows {
                assert_eq!(values.content.len(), columns.len(), "{statement}");
                let values = columns.iter().cloned().zip(&values.content);
                let row = values.filter_map(|(column, value)| Some((column, literal(value)?)));
                rows.push(Row(row.collect()));
            }
        }
        for table in tables {
            assert!(
                rows.contains_key(*table),
                "no .sql file has rows for {table}"
            );
        }
        Database(rows)
    }

    pub(crate) fn rows(&self, table: &str) -> &[Row] {
        &self.0[table]
    }
}

/// The statements that create `tables` or insert rows into them. The others are
/// dropped one by one: all of them together would take gigabytes of memory.
fn parse(script: &str, tables: &[&str]) -> Result<Vec<Statement>, ParserError> {
    let script = script.trim_start_matches('\u{feff}');
    let mut parser = Parser::new(&PostgreSqlDialect {}).try_with_sql(script)?;
    let mut statements = Vec::new();
    loop {
        while parser.consume_token(&Token::SemiColon) {}
        if parser.peek_token_ref().token == Token::EOF {
            return Ok(statements);
        }
        let statement = parser.parse_statement()?;
        if table_of(&statement).is_some_and(|name| tables.contains(&unqualified(name).as_str())) {
            statements.push(statement);
        }
    }
}

/// The table that a statement creates or inserts rows into.
fn table_of(statement: &Statement) -> Option<&ObjectName> {
    match statement {
        Statement::CreateTable(create) => Some(&create.name),
        Statement::Insert(insert) => match &insert.table {
            TableObject::TableName(name) => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// A table or column name, in lower case and without a schema.
fn unqualified(name: &ObjectName) -> String {
    let last = name.0.last().and_then(|part| part.as_ident());
    last.expect("a name").value.to_lowercase()
}

/// The text of a literal, or `None` for NULL.
fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Value(value) => match &value.value {
            Value::Null => None,
            Value::Number(text, _) | Value::SingleQuotedString(text) => Some(text.clone()),
            other => panic!("not a number or a string: {other}"),
        },
        Expr::UnaryOp {
            op: UnaryOperator::Minus,
            expr,
        } => Some(format!("-{}", literal(expr)?)),
        other => panic!("not a plain value: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "CREATE TABLE epsg_extent (
        extent_code INTEGER NOT NULL, extent_name VARCHAR(80), west FLOAT,
        CONSTRAINT pk_extent PRIMARY KEY ( extent_code, west ) );";

    fn rows(script: &str) -> Vec<[Option<String>; 3]> {
        let tables = &["epsg_extent"];
        let db = Database::from_statements(&parse(script, tables).unwrap(), tables);
        (db.rows("epsg_extent").iter())
            .map(|row| ["extent_code", "extent_name", "west"].map(|c| row.get(c).map(Into::into)))
            .collect()
    }

    fn row(code: &str, name: &str, west: Option<&str>) -> [Option<String>; 3] {
        [Some(code), Some(name), west].map(|value| value.map(Into::into))
    }

    #[test]
    fn rows_in_the_order_of_the_table() {
        let data = "-- it's a comment;
            INSERT INTO epsg_other VALUES ( 9, 'x' );\r
            INSERT INTO epsg_extent VALUES ( 1, 'Cote d''Ivoire; (on, off) -- shore', -8.61 );\r
            INSERT INTO epsg_extent VALUES ( 2, '', NULL );";
        let expected = [
            row("1", "Cote d'Ivoire; (on, off) -- shore", Some("-8.61")),
            row("2", "", None),
        ];
        assert_eq!(rows(&format!("{TABLE}{data}")), expected);
        // The data script comes first by name.
        assert_eq!(rows(&format!("{data}{TABLE}")), expected);
    }

    #[test]
    fn rows_with_their_own_column_names() {
        let data = r#"insert into "epsg"."epsg_extent" ("west", "extent_code", "extent_name")
            values (1.5, 1, 'a'), (2, 2, 'b')"#;
        let expected = [row("1", "a", Some("1.5")), row("2", "b", Some("2"))];
        assert_eq!(rows(data), expected);
        assert_eq!(rows(&format!("{TABLE}{data}")), expected);
    }

    #[test]
    #[should_panic(expected = "no .sql file has rows for epsg_extent")]
    fn missing_table() {
        rows(TABLE);
    }
}
