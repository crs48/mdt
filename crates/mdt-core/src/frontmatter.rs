//! Header syntax for editable drafts and the exact metadata bytes of sealed files.
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};

pub(crate) const MAX_HEADER: usize = 16 * 1024;

/// A delimiter occupies its own LF-terminated line. A TOML multiline string may
/// contain such a line, so close only after a syntactically complete header.
pub(crate) fn parse<T: DeserializeOwned>(file: &str) -> Result<Option<(T, &str)>> {
    let (rest, delimiter, toml) = if let Some(rest) = file.strip_prefix("+++\n") {
        (rest, "\n+++\n", true)
    } else if let Some(rest) = file.strip_prefix("---\n") {
        (rest, "\n---\n", false)
    } else {
        return Ok(None);
    };
    if toml {
        let mut last_error = None;
        for (index, _) in rest
            .match_indices(delimiter)
            .take_while(|(i, _)| *i <= MAX_HEADER)
        {
            match toml::de::Deserializer::parse(&rest[..index]) {
                Ok(parsed) => {
                    let header = T::deserialize(parsed).context("Invalid MDT TOML header")?;
                    return Ok(Some((header, &rest[index + delimiter.len()..])));
                }
                Err(error) => last_error = Some(error),
            }
        }
        if let Some(error) = last_error {
            return Err(error).context("Invalid MDT TOML header");
        }
        anyhow::bail!("Missing MDT header terminator within 16 KiB");
    }
    let (raw, body) = rest
        .split_once(delimiter)
        .context("Missing MDT header terminator")?;
    ensure!(raw.len() <= MAX_HEADER, "MDT header exceeds 16 KiB");
    Ok(Some((
        serde_json::from_str(raw).context("Invalid legacy MDT JSON header")?,
        body,
    )))
}

pub(crate) fn render(header: &impl Serialize, body: &str) -> Result<String> {
    let header = toml::to_string_pretty(header)?;
    ensure!(header.len() <= MAX_HEADER, "MDT header exceeds 16 KiB");
    Ok(format!("+++\n{header}+++\n{body}"))
}
