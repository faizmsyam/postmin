//! Minimal RFC 4180 CSV: quoted fields, doubled quotes, CRLF, blank lines ignored.
//! Deliberately not a dependency: the runner only needs a header row plus string cells.

use crate::model::Var;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub fn parse(input: &str) -> Result<Table, String> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' => {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                    }
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => in_quotes = true,
            ',' => record.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err("CSV: tanda kutip tidak ditutup".into());
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }

    // Blank lines are separators, not empty rows.
    records.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    let Some(header) = records.first().cloned() else {
        return Ok(Table {
            header: Vec::new(),
            rows: Vec::new(),
        });
    };
    let header: Vec<String> = header.iter().map(|h| h.trim().to_string()).collect();
    if header.iter().any(|h| h.is_empty()) {
        return Err("CSV: nama kolom kosong".into());
    }
    let rows = records
        .into_iter()
        .skip(1)
        .map(|r| {
            let mut r = r;
            r.resize(header.len(), String::new());
            r.truncate(header.len());
            r
        })
        .collect();
    Ok(Table { header, rows })
}

/// CSV rows as variable maps. Empty cells are skipped so a row can override only some
/// variables (`{{id}}` stays from the environment when the column is blank).
pub fn rows_to_vars(table: &Table) -> Vec<BTreeMap<String, Var>> {
    table
        .rows
        .iter()
        .map(|row| {
            table
                .header
                .iter()
                .zip(row.iter())
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| {
                    (
                        k.clone(),
                        Var {
                            value: v.clone(),
                            secret: false,
                        },
                    )
                })
                .collect()
        })
        .collect()
}

/// JSON data rows: `[{"id": 1}, {"id": 2}]` or `{"rows": [...]}`. Non-scalars are
/// re-serialised so a nested object still substitutes as text.
pub fn json_to_rows(input: &str) -> Result<Vec<BTreeMap<String, Var>>, String> {
    let v: serde_json::Value =
        serde_json::from_str(input).map_err(|e| format!("JSON data tidak valid: {e}"))?;
    let arr = match &v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Object(o) => match o.get("rows") {
            Some(serde_json::Value::Array(a)) => a.clone(),
            _ => return Err("JSON data harus array atau {{\"rows\": [...]}}".into()),
        },
        _ => return Err("JSON data harus array atau {{\"rows\": [...]}}".into()),
    };
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("baris {} bukan object", i + 1))?;
        let mut row = BTreeMap::new();
        for (k, v) in obj {
            let text = match v {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => continue,
                other => other.to_string(),
            };
            row.insert(
                k.clone(),
                Var {
                    value: text,
                    secret: false,
                },
            );
        }
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_with_commas_and_quotes() {
        let t = parse("id,name\n1,\"Budi, S.Kom\"\n2,\"say \"\"hi\"\"\"\n").unwrap();
        assert_eq!(t.header, vec!["id", "name"]);
        assert_eq!(t.rows[0][1], "Budi, S.Kom");
        assert_eq!(t.rows[1][1], "say \"hi\"");
    }

    #[test]
    fn crlf_blank_lines_and_short_rows() {
        let t = parse("a,b\r\n1,2\r\n\r\n3\r\n").unwrap();
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1], vec!["3", ""]);
    }

    #[test]
    fn rows_become_vars_skipping_blanks() {
        let t = parse("id,token\n7,\n8,xyz\n").unwrap();
        let rows = rows_to_vars(&t);
        assert_eq!(rows[0].len(), 1, "empty cell must not override the env");
        assert_eq!(rows[0]["id"].value, "7");
        assert_eq!(rows[1]["token"].value, "xyz");
    }

    #[test]
    fn unclosed_quote_is_an_error() {
        assert!(parse("a\n\"oops").is_err());
    }

    #[test]
    fn json_rows_scalarise() {
        let rows = json_to_rows(r#"[{"id":1,"tags":[1,2]},{"id":"x","skip":null}]"#).unwrap();
        assert_eq!(rows[0]["id"].value, "1");
        assert_eq!(rows[0]["tags"].value, "[1,2]");
        assert!(!rows[1].contains_key("skip"));
    }
}
