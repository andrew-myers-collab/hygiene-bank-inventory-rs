//! Errors. A rule error has a stable code such as HYG003.

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A rule of the tool failed. The message starts with a small letter.
    Rule { code: String, message: String },
    /// The command line is wrong.
    Usage(String),
    /// A file cannot be read or written.
    Input(String),
}

impl Error {
    pub fn rule(code: &str, message: &str) -> Error {
        Error::Rule {
            code: code.to_string(),
            message: message.to_string(),
        }
    }

    /// The rule code, or an empty string for other errors.
    pub fn code(&self) -> String {
        match self {
            Error::Rule { code, .. } => code.clone(),
            _ => String::new(),
        }
    }
}

/// Make the first letter a capital letter.
pub fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
