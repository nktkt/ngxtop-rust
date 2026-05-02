use crate::log_parser::{FieldValue, Record};
use crate::table::render_table;
use crate::{boxed_error, NgxResult};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params_from_iter, Connection};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct ReportQuery {
    pub label: String,
    pub sql: String,
}

pub struct Processor {
    conn: Connection,
    fields: Vec<String>,
    queries: Vec<ReportQuery>,
    begin: Option<Instant>,
}

impl Processor {
    pub fn new(queries: Vec<ReportQuery>, fields: Vec<String>) -> NgxResult<Self> {
        let conn = Connection::open_in_memory()?;
        let fields = dedup(fields);
        if fields.is_empty() {
            return Err(boxed_error("processor needs at least one field"));
        }

        let columns = fields
            .iter()
            .map(|field| format!("{} NUMERIC", quote_ident(field)))
            .collect::<Vec<_>>()
            .join(",");
        conn.execute(&format!("CREATE TABLE log ({columns})"), [])?;

        Ok(Self {
            conn,
            fields,
            queries,
            begin: None,
        })
    }

    pub fn start(&mut self) {
        if self.begin.is_none() {
            self.begin = Some(Instant::now());
        }
    }

    pub fn process_records(&mut self, records: impl IntoIterator<Item = Record>) -> NgxResult<()> {
        self.start();
        for record in records {
            self.insert_record(&record)?;
        }
        Ok(())
    }

    pub fn insert_record(&mut self, record: &Record) -> NgxResult<()> {
        self.start();
        let columns = self
            .fields
            .iter()
            .map(|field| quote_ident(field))
            .collect::<Vec<_>>()
            .join(",");
        let placeholders = std::iter::repeat_n("?", self.fields.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("INSERT INTO log ({columns}) VALUES ({placeholders})");
        let values = self
            .fields
            .iter()
            .map(|field| {
                record
                    .get(field)
                    .map(to_sql_value)
                    .unwrap_or(SqlValue::Null)
            })
            .collect::<Vec<_>>();
        self.conn.execute(&sql, params_from_iter(values))?;
        Ok(())
    }

    pub fn report(&self) -> NgxResult<String> {
        let Some(begin) = self.begin else {
            return Ok(String::new());
        };

        let count = self.count()?;
        let duration = begin.elapsed().as_secs_f64().max(0.001);
        let mut output = vec![format!(
            "running for {:.0} seconds, {} records processed: {:.2} req/sec",
            begin.elapsed().as_secs_f64(),
            count,
            count as f64 / duration
        )];

        for query in &self.queries {
            let table = self.run_query(&query.sql).map_err(|error| {
                boxed_error(format!(
                    "failed to run report query `{}`: {error}",
                    query.sql
                ))
            })?;
            if query.label.is_empty() {
                output.push(table);
            } else {
                output.push(format!("{}\n{}", query.label, table));
            }
        }

        Ok(output.join("\n\n"))
    }

    pub fn count(&self) -> NgxResult<u64> {
        let count: i64 = self
            .conn
            .query_row("SELECT count(1) FROM log", [], |row| row.get(0))?;
        Ok(count as u64)
    }

    fn run_query(&self, sql: &str) -> NgxResult<String> {
        let mut statement = self.conn.prepare(sql)?;
        let headers = statement
            .column_names()
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>();
        let column_count = statement.column_count();

        let mut rows = Vec::new();
        let mut query_rows = statement.query([])?;
        while let Some(row) = query_rows.next()? {
            let mut cells = Vec::with_capacity(column_count);
            for idx in 0..column_count {
                cells.push(format_sql_value(row.get_ref(idx)?));
            }
            rows.push(cells);
        }

        Ok(render_table(&headers, &rows))
    }
}

fn to_sql_value(value: &FieldValue) -> SqlValue {
    match value {
        FieldValue::Int(value) => SqlValue::Integer(*value),
        FieldValue::Float(value) => SqlValue::Real(*value),
        FieldValue::Text(value) => SqlValue::Text(value.clone()),
        FieldValue::Null => SqlValue::Null,
    }
}

fn format_sql_value(value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(value) => value.to_string(),
        ValueRef::Real(value) => format!("{value:.3}"),
        ValueRef::Text(value) => String::from_utf8_lossy(value).into_owned(),
        ValueRef::Blob(_) => "<blob>".to_string(),
    }
}

pub fn quote_ident(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn dedup(fields: Vec<String>) -> Vec<String> {
    let mut unique = Vec::new();
    for field in fields {
        if !unique.contains(&field) {
            unique.push(field);
        }
    }
    unique
}
