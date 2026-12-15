//! The limits apply before schema defaults. Count the document table as level one.
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use toml_parser::{Source, lexer::TokenKind};

pub const MAX_HEADER: usize = 64 * 1024;
pub const MAX_DEPTH: usize = 8;
pub const MAX_FIELDS: usize = 1024;
pub const MAX_COLLECTION: usize = 256;
pub const FENCES: usize = "+++\n+++\n".len();

/// Use the TOML lexer rather than parsing every possible prefix. A string can
/// contain thousands of delimiter lines. Never tokenize the Markdown suffix.
fn split(rest: &str) -> Result<(&str, &str)> {
    use TokenKind::*;
    let window = &rest[..rest.floor_char_boundary(rest.len().min(MAX_HEADER))];
    let mut nesting = 1usize;
    let mut fields = 0usize;
    let mut dots = 0usize;
    for token in Source::new(window).lex() {
        match token.kind() {
            Newline => {
                let end = token.span().end();
                if let Some(body) = rest[end..].strip_prefix("+++\n") {
                    return Ok((&rest[..end], body));
                }
                dots = 0;
            }
            // Reject pathological nesting and key paths before TOML materializes
            // the tree. The exact limits (including implicit tables) follow below.
            LeftSquareBracket | LeftCurlyBracket => {
                nesting += 1;
                ensure!(nesting <= MAX_DEPTH, "Header exceeds nesting limit");
            }
            RightSquareBracket | RightCurlyBracket => nesting = nesting.saturating_sub(1),
            Equals => {
                fields += 1;
                ensure!(fields <= MAX_FIELDS, "Too many header fields");
                dots = 0;
            }
            Dot => {
                dots += 1;
                ensure!(dots < MAX_DEPTH, "Header key path too deep");
            }
            Comma => dots = 0,
            _ => {}
        }
    }
    anyhow::bail!("Missing MDT header terminator within 64 KiB")
}

// Validate the untyped tree before projecting into the closed, typed schema.
fn check(value: &serde_json::Value, depth: usize, fields: &mut usize) -> Result<()> {
    match value {
        serde_json::Value::Object(table) => {
            ensure!(depth <= MAX_DEPTH, "Header exceeds nesting limit");
            ensure!(table.len() <= MAX_COLLECTION, "Header table too large");
            *fields += table.len();
            ensure!(*fields <= MAX_FIELDS, "Too many header fields");
            for (key, child) in table {
                // Serde also accepts positional arrays for structs. MDT has
                // named tables only, including entries in arrays of tables.
                if let Some(items) = child.as_array() {
                    ensure!(
                        !matches!(
                            key.as_str(),
                            "metadata" | "source" | "revision" | "withdrawal" | "interaction"
                        ),
                        "Expected a TOML table for {key}"
                    );
                    if matches!(key.as_str(), "options" | "attachments") {
                        ensure!(
                            !items.iter().any(serde_json::Value::is_array),
                            "Expected named fields in {key}"
                        );
                    }
                }
                check(child, depth + 1, fields)?;
            }
        }
        serde_json::Value::Array(array) => {
            ensure!(depth <= MAX_DEPTH, "Header exceeds nesting limit");
            ensure!(array.len() <= MAX_COLLECTION, "Header array too large");
            for child in array {
                check(child, depth + 1, fields)?;
            }
        }
        // Serde converts non-finite TOML floats to null in a JSON tree.
        // Neither representation can be a value in the signed schema.
        serde_json::Value::Null => anyhow::bail!("Invalid TOML number"),
        serde_json::Value::Number(n) => ensure!(n.is_i64() || n.is_u64(), "Expected an integer"),
        _ => {}
    }
    Ok(())
}

pub(crate) fn parse<T: DeserializeOwned>(file: &str) -> Result<Option<(T, &str)>> {
    let Some(rest) = file.strip_prefix("+++\n") else {
        // Never publish malformed or obsolete front matter as ordinary prose.
        let first = file
            .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
            .split(['\r', '\n'])
            .next()
            .unwrap_or_default()
            .trim_end();
        ensure!(
            !matches!(first, "+++" | "---"),
            "Use +++ on the first line with LF and no BOM"
        );
        return Ok(None);
    };
    let (raw, body) = split(rest)?;
    let tree = toml::from_str(raw).context("Invalid MDT TOML header")?;
    check(&tree, 1, &mut 0)?;
    Ok(Some((
        serde_json::from_value(tree).context("Invalid MDT header fields")?,
        body,
    )))
}

pub(crate) fn render(header: &impl Serialize, body: &str) -> Result<String> {
    let header = toml::to_string_pretty(header)?;
    ensure!(header.len() <= MAX_HEADER, "MDT header exceeds 64 KiB");
    Ok(format!("+++\n{header}+++\n{body}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn valid(raw: &str) -> bool {
        parse::<Value>(&format!("+++\n{raw}\n+++\nbody")).is_ok()
    }

    #[test]
    fn tables_cannot_use_positional_arrays() {
        assert!(!valid("metadata.revision = ['root', ['parent']]"));
        assert!(!valid("interaction.options = [['a','Art'],['b','Books']]"));
        assert!(valid("interaction.options = [{id='a',label='Art'}]"));
    }

    #[test]
    fn non_integer_numbers_cannot_be_coerced_to_missing_fields() {
        for value in ["nan", "-inf", "inf", "1.0"] {
            assert!(!valid(&format!("reply_to = {value}")));
        }
    }

    #[test]
    fn limit_container_depth_including_implicit_tables() {
        assert!(valid("a.b.c.d.e.f.g.h = 1"));
        assert!(!valid("a.b.c.d.e.f.g.h.i = 1"));
        assert!(valid("a = [[[[[[[1]]]]]]]"));
        assert!(!valid("a = [[[[[[[[1]]]]]]]]"));
        assert!(!valid(&format!(
            "x = {}1{}",
            "[".repeat(8000),
            "]".repeat(8000)
        )));
        assert!(valid("a = '[[[[[[[[[..........'"));
    }

    #[test]
    fn limit_each_collection_and_total_number_of_keys() {
        let list = |n| format!("a = [{}]", "0,".repeat(n));
        assert!(valid(&list(256)));
        assert!(!valid(&list(257)));
        let pairs = |n| (0..n).map(|i| format!("k{i}=1\n")).collect::<String>();
        assert!(valid(&pairs(256)));
        assert!(!valid(&pairs(257)));
        let full = (0..4)
            .map(|i| format!("[t{i}]\n{}", pairs(255)))
            .collect::<String>();
        assert!(valid(&full));
        assert!(!valid(&(full + "extra=1")));
    }

    #[test]
    fn delimiter_inside_literal_or_basic_string_is_data() {
        for quote in ["'''", "\"\"\""] {
            let embedded = "+++\n".repeat(10_000);
            let file = format!("+++\nx = {quote}\n{embedded}{quote}\n+++\nbody\n+++\nend");
            let (map, body) = parse::<Value>(&file).unwrap().unwrap();
            assert_eq!(map["x"], embedded);
            assert_eq!(body, "body\n+++\nend");
        }
    }
}
