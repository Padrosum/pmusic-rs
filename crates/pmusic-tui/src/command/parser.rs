//! Komut satırı ayrıştırıcı (Go `internal/ui/command/parser.go` karşılığı).
//!
//! Tırnaklı argümanlar, ters bölü kaçışı, `--ad=değer`, `-f değer`, `!` soneki
//! ve `--` sonrası konumsal argümanlar. Kısa bayrak yalnız tek harfse tanınır;
//! böylece `-30` gibi negatif sayılar konumsal kalır.

use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedCommand {
    pub raw: String,
    pub name: String,
    pub bang: bool,
    pub args: Vec<String>,
    pub flags: HashMap<String, String>,
    pub bool_flags: HashMap<String, bool>,
}

impl ParsedCommand {
    pub fn arg(&self, index: usize) -> Option<&str> {
        self.args.get(index).map(String::as_str)
    }

    pub fn flag(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }

    pub fn bool_flag(&self, name: &str) -> bool {
        self.bool_flags.get(name).copied().unwrap_or(false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ParseError {
    pub message: String,
}

impl ParseError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Girdiyi ayrıştırır. `value_flags` değer bekleyen bayrak adlarını verir.
pub fn parse(input: &str, value_flags: &[&str]) -> Result<ParsedCommand, ParseError> {
    let raw = input.to_string();
    let mut parsed = ParsedCommand {
        raw,
        ..Default::default()
    };

    let trimmed = input.trim();
    let body = trimmed.strip_prefix(':').unwrap_or(trimmed).trim();
    if body.is_empty() {
        return Ok(parsed);
    }

    let tokens = lex(body)?;
    let mut name = tokens[0].clone();
    if let Some(stripped) = name.strip_suffix('!') {
        parsed.bang = true;
        name = stripped.to_string();
    }
    parsed.name = name;

    let mut positional = false;
    let mut index = 1;
    while index < tokens.len() {
        let token = &tokens[index];
        if !positional && token == "--" {
            positional = true;
            index += 1;
            continue;
        }
        if !positional && let Some(flag) = split_flag(token) {
            match flag {
                Flag::WithValue(name, value) => {
                    if name.is_empty() {
                        return Err(ParseError::new("flag name cannot be empty"));
                    }
                    parsed.flags.insert(name, value);
                }
                Flag::Short(name) | Flag::Long(name) => {
                    if value_flags.contains(&name.as_str()) {
                        let Some(value) = tokens.get(index + 1) else {
                            return Err(ParseError::new(format!("flag -{name} requires a value")));
                        };
                        parsed.flags.insert(name, value.clone());
                        index += 1;
                    } else {
                        parsed.bool_flags.insert(name, true);
                    }
                }
            }
            index += 1;
            continue;
        }
        parsed.args.push(token.clone());
        index += 1;
    }

    Ok(parsed)
}

enum Flag {
    Short(String),
    Long(String),
    WithValue(String, String),
}

/// Uzun (`--ad`) ya da tek harfli kısa (`-f`) bayrak ayrımı.
fn split_flag(token: &str) -> Option<Flag> {
    if let Some(body) = token.strip_prefix("--")
        && !body.is_empty()
    {
        if let Some((name, value)) = body.split_once('=') {
            return Some(Flag::WithValue(name.to_string(), value.to_string()));
        }
        return Some(Flag::Long(body.to_string()));
    }
    if let Some(body) = token.strip_prefix('-')
        && !body.is_empty()
        && !body.starts_with('-')
    {
        let mut chars = body.chars();
        let first = chars.next()?;
        if chars.next().is_none() && first.is_ascii_alphabetic() {
            return Some(Flag::Short(body.to_string()));
        }
        if let Some((name, value)) = body.split_once('=')
            && name.len() == 1
            && name.chars().next()?.is_ascii_alphabetic()
        {
            return Some(Flag::WithValue(name.to_string(), value.to_string()));
        }
    }
    None
}

/// Boşluk, tırnak ve kaçış kurallarıyla simgeleştirme.
fn lex(input: &str) -> Result<Vec<String>, ParseError> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut in_token = false;

    for ch in input.chars() {
        if escaped {
            buffer.push(ch);
            escaped = false;
            in_token = true;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            in_token = true;
            continue;
        }
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else {
                buffer.push(ch);
            }
            in_token = true;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            in_token = true;
            continue;
        }
        if ch.is_whitespace() {
            if in_token {
                out.push(std::mem::take(&mut buffer));
                in_token = false;
            }
            continue;
        }
        buffer.push(ch);
        in_token = true;
    }

    if escaped {
        buffer.push('\\');
    }
    if let Some(active) = quote {
        return Err(ParseError::new(format!("unterminated {active} quote")));
    }
    if in_token {
        out.push(buffer);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_is_not_an_error() {
        let parsed = parse("", &[]).unwrap();
        assert!(parsed.name.is_empty());
        let parsed = parse(":   ", &[]).unwrap();
        assert!(parsed.name.is_empty());
    }

    #[test]
    fn parses_name_args_and_quotes() {
        let parsed = parse(r#":play "Fade to Black" 2"#, &[]).unwrap();
        assert_eq!(parsed.name, "play");
        assert_eq!(
            parsed.args,
            vec!["Fade to Black".to_string(), "2".to_string()]
        );
    }

    #[test]
    fn bang_suffix_is_detected() {
        let parsed = parse(":quit!", &[]).unwrap();
        assert_eq!(parsed.name, "quit");
        assert!(parsed.bang);
    }

    #[test]
    fn negative_numbers_stay_positional() {
        let parsed = parse(":seek -30", &[]).unwrap();
        assert_eq!(parsed.args, vec!["-30".to_string()]);
        assert!(parsed.flags.is_empty());
    }

    #[test]
    fn value_flags_consume_next_token() {
        let parsed = parse(":download sorgu -f Rock", &["f"]).unwrap();
        assert_eq!(parsed.flag("f"), Some("Rock"));
        assert_eq!(parsed.args, vec!["sorgu".to_string()]);

        let parsed = parse(":download sorgu --folder=Rock", &["folder"]).unwrap();
        assert_eq!(parsed.flag("folder"), Some("Rock"));
    }

    #[test]
    fn missing_flag_value_is_an_error() {
        assert!(parse(":download sorgu -f", &["f"]).is_err());
    }

    #[test]
    fn double_dash_forces_positional() {
        let parsed = parse(":download -- -f", &["f"]).unwrap();
        assert_eq!(parsed.args, vec!["-f".to_string()]);
    }

    #[test]
    fn unterminated_quote_is_an_error() {
        let err = parse(r#":play "yarım"#, &[]).unwrap_err();
        assert!(err.message.contains("unterminated"));
    }

    #[test]
    fn escapes_and_unicode_survive() {
        let parsed = parse(r#":play Duman\ Seni"#, &[]).unwrap();
        assert_eq!(parsed.args, vec!["Duman Seni".to_string()]);
        let parsed = parse(":play 'Şebnem Ferah'", &[]).unwrap();
        assert_eq!(parsed.args, vec!["Şebnem Ferah".to_string()]);
    }
}
