//! A small JSON reader. It is enough for catalog.json; it keeps the key order.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// The value of a key in an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|p| p.0 == key).map(|p| &p.1),
            _ => None,
        }
    }
}

struct Reader {
    chars: Vec<char>,
    pos: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn fail(&self, what: &str) -> String {
        format!("{} at character {}", what, self.pos + 1)
    }

    fn expect_word(&mut self, word: &str, value: Json) -> Result<Json, String> {
        for w in word.chars() {
            if self.peek() != Some(w) {
                return Err(self.fail("bad literal"));
            }
            self.pos += 1;
        }
        Ok(value)
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_space();
        match self.peek() {
            None => Err(self.fail("unexpected end")),
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => Ok(Json::Str(self.string()?)),
            Some('t') => self.expect_word("true", Json::Bool(true)),
            Some('f') => self.expect_word("false", Json::Bool(false)),
            Some('n') => self.expect_word("null", Json::Null),
            Some(_) => self.number(),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut pairs = Vec::new();
        self.skip_space();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Obj(pairs));
        }
        loop {
            self.skip_space();
            if self.peek() != Some('"') {
                return Err(self.fail("expected a key"));
            }
            let key = self.string()?;
            self.skip_space();
            if self.peek() != Some(':') {
                return Err(self.fail("expected ':'"));
            }
            self.pos += 1;
            let v = self.value()?;
            pairs.push((key, v));
            self.skip_space();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some('}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                _ => return Err(self.fail("expected ',' or '}'")),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_space();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some(']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err(self.fail("expected ',' or ']'")),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut n: u32 = 0;
        for _ in 0..4 {
            let c = self.peek().ok_or_else(|| self.fail("bad escape"))?;
            let d = c.to_digit(16).ok_or_else(|| self.fail("bad escape"))?;
            n = n * 16 + d;
            self.pos += 1;
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or_else(|| self.fail("open string"))?;
            self.pos += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let e = self.peek().ok_or_else(|| self.fail("open string"))?;
                    self.pos += 1;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut code = self.hex4()?;
                            // Join a surrogate pair into one character.
                            if (0xD800..0xDC00).contains(&code) && self.peek() == Some('\\') {
                                self.pos += 2;
                                let low = self.hex4()?;
                                code = 0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err(self.fail("bad escape")),
                    }
                }
                _ => out.push(c),
            }
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        match text.parse::<f64>() {
            Ok(n) if !text.is_empty() => Ok(Json::Num(n)),
            _ => Err(self.fail("bad value")),
        }
    }
}

/// Parse a JSON document. The error text gives the character position.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut r = Reader {
        chars: text.chars().collect(),
        pos: 0,
    };
    // Skip a byte order mark if one is there.
    if r.peek() == Some('\u{feff}') {
        r.pos += 1;
    }
    let v = r.value()?;
    r.skip_space();
    if r.pos != r.chars.len() {
        return Err(r.fail("extra data"));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::{parse, Json};

    #[test]
    fn parses_objects_in_order() {
        let v = parse(r#"{"b": [1, "x\n", true, null], "a": {"c": -2.5e1}}"#).unwrap();
        match &v {
            Json::Obj(pairs) => assert_eq!(pairs[0].0, "b"),
            _ => panic!("not an object"),
        }
        assert_eq!(
            v.get("b"),
            Some(&Json::Arr(vec![
                Json::Num(1.0),
                Json::Str("x\n".to_string()),
                Json::Bool(true),
                Json::Null
            ]))
        );
        assert_eq!(v.get("a").unwrap().get("c"), Some(&Json::Num(-25.0)));
    }

    #[test]
    fn rejects_broken_text() {
        for bad in ["", "{", "[1,]", "{\"a\" 1}", "tru", "{} x", "\"open"] {
            assert!(parse(bad).is_err(), "{}", bad);
        }
    }
}
