//! Strict, dependency-free RFC 8259 JSON parser.

use std::collections::BTreeMap;
use std::fmt;

/// Containers may nest this deep; one level more is rejected.
const MAX_DEPTH: usize = 128;

/// Parse failure with the 1-based line and column (in characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at line {}, column {}",
            self.message, self.line, self.col
        )
    }
}

impl std::error::Error for JsonError {}

/// A JSON number. Integer literals that fit `i64` stay exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JsonNumber {
    Int(i64),
    Float(f64),
}

impl JsonNumber {
    /// Returns the value only for integers; floats are never truncated.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(i) => Some(i),
            Self::Float(_) => None,
        }
    }

    /// Returns the value only for non-negative integers.
    pub fn as_u64(&self) -> Option<u64> {
        self.as_i64().and_then(|i| u64::try_from(i).ok())
    }

    /// Returns any number as `f64`, rounding integers beyond 2^53.
    pub fn as_f64(&self) -> f64 {
        match *self {
            Self::Int(i) => i as f64,
            Self::Float(f) => f,
        }
    }
}

/// A parsed JSON document node.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(JsonNumber),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_number().and_then(|n| n.as_i64())
    }

    pub fn as_u64(&self) -> Option<u64> {
        self.as_number().and_then(|n| n.as_u64())
    }

    pub fn as_f64(&self) -> Option<f64> {
        self.as_number().map(|n| n.as_f64())
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    fn as_number(&self) -> Option<JsonNumber> {
        match *self {
            Self::Number(n) => Some(n),
            _ => None,
        }
    }

    /// Looks up an object member; `None` for a missing key or a non-object.
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?.get(key)
    }
}

/// Parses a complete JSON document. Duplicate object keys keep the last value.
pub fn parse_json(input: &str) -> Result<JsonValue, JsonError> {
    let mut parser = Parser {
        input,
        pos: 0,
        depth: 0,
    };
    parser.skip_whitespace();
    let value = parser.value()?;
    parser.skip_whitespace();
    if parser.pos < input.len() {
        return Err(parser.error("unexpected trailing characters"));
    }
    Ok(value)
}

/// Recursive-descent state. `pos` is a byte offset into `input`.
struct Parser<'a> {
    input: &'a str,
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.pos).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.pos += 1;
        }
        found
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn error(&self, message: &str) -> JsonError {
        self.error_at(self.pos, message)
    }

    fn error_at(&self, pos: usize, message: &str) -> JsonError {
        let before = &self.input.as_bytes()[..pos];
        let line_start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        // Skipping UTF-8 continuation bytes counts characters.
        let chars = before[line_start..]
            .iter()
            .filter(|&&b| b & 0xC0 != 0x80)
            .count();
        JsonError {
            line: 1 + before.iter().filter(|&&b| b == b'\n').count(),
            col: 1 + chars,
            message: message.to_owned(),
        }
    }

    fn value(&mut self) -> Result<JsonValue, JsonError> {
        match self.peek() {
            Some(b'n') => self.literal("null", JsonValue::Null),
            Some(b't') => self.literal("true", JsonValue::Bool(true)),
            Some(b'f') => self.literal("false", JsonValue::Bool(false)),
            Some(b'"') => self.string().map(JsonValue::String),
            Some(b'[') => self.container(Self::array),
            Some(b'{') => self.container(Self::object),
            Some(b'-' | b'0'..=b'9') => self.number().map(JsonValue::Number),
            Some(_) => Err(self.error("expected a JSON value")),
            None => Err(self.error("unexpected end of input")),
        }
    }

    fn literal(&mut self, word: &str, value: JsonValue) -> Result<JsonValue, JsonError> {
        if !self.input[self.pos..].starts_with(word) {
            return Err(self.error("expected a JSON value"));
        }
        self.pos += word.len();
        Ok(value)
    }

    /// Bounds recursion, so hostile input cannot overflow the stack.
    fn container(
        &mut self,
        parse: fn(&mut Self) -> Result<JsonValue, JsonError>,
    ) -> Result<JsonValue, JsonError> {
        if self.depth == MAX_DEPTH {
            return Err(self.error("maximum nesting depth exceeded"));
        }
        self.depth += 1;
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn array(&mut self) -> Result<JsonValue, JsonError> {
        self.pos += 1; // `[`
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.eat(b']') {
            return Ok(JsonValue::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.value()?);
            self.skip_whitespace();
            if self.eat(b']') {
                return Ok(JsonValue::Array(items));
            }
            if !self.eat(b',') {
                return Err(self.error("expected ',' or ']'"));
            }
        }
    }

    fn object(&mut self) -> Result<JsonValue, JsonError> {
        self.pos += 1; // `{`
        let mut members = BTreeMap::new();
        self.skip_whitespace();
        if self.eat(b'}') {
            return Ok(JsonValue::Object(members));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(self.error("expected a string key"));
            }
            let key = self.string()?;
            self.skip_whitespace();
            if !self.eat(b':') {
                return Err(self.error("expected ':'"));
            }
            self.skip_whitespace();
            members.insert(key, self.value()?);
            self.skip_whitespace();
            if self.eat(b'}') {
                return Ok(JsonValue::Object(members));
            }
            if !self.eat(b',') {
                return Err(self.error("expected ',' or '}'"));
            }
        }
    }

    /// Parses a string, starting at its opening quote.
    fn string(&mut self) -> Result<String, JsonError> {
        self.pos += 1;
        let mut out = String::new();
        // Start of the pending unescaped run. A run begins and ends next to an
        // ASCII byte, so slicing it never splits a character.
        let mut run = self.pos;
        loop {
            match self.peek() {
                None => return Err(self.error("unterminated string")),
                Some(b'"') => {
                    out.push_str(&self.input[run..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    out.push_str(&self.input[run..self.pos]);
                    out.push(self.escape()?);
                    run = self.pos;
                }
                Some(0x00..=0x1F) => {
                    return Err(self.error("unescaped control character in string"));
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    /// Parses an escape sequence, starting at its backslash.
    fn escape(&mut self) -> Result<char, JsonError> {
        let start = self.pos;
        self.pos += 1;
        let ch = match self.peek() {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.pos += 1;
                return self.unicode_escape(start);
            }
            _ => return Err(self.error_at(start, "invalid escape sequence")),
        };
        self.pos += 1;
        Ok(ch)
    }

    /// Decodes the digits after `\u`, joining a UTF-16 surrogate pair.
    fn unicode_escape(&mut self, start: usize) -> Result<char, JsonError> {
        const LONE: &str = "lone UTF-16 surrogate";
        let mut code = self.hex4()?;
        if (0xD800..0xDC00).contains(&code) {
            if !self.input[self.pos..].starts_with("\\u") {
                return Err(self.error_at(start, LONE));
            }
            self.pos += 2;
            let low = self.hex4()?;
            if !(0xDC00..0xE000).contains(&low) {
                return Err(self.error_at(start, LONE));
            }
            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
        }
        // Only an unpaired low surrogate is left to fail here.
        char::from_u32(code).ok_or_else(|| self.error_at(start, LONE))
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = self
                .peek()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or_else(|| self.error("expected four hex digits after \\u"))?;
            code = code * 16 + digit;
            self.pos += 1;
        }
        Ok(code)
    }

    fn number(&mut self) -> Result<JsonNumber, JsonError> {
        let start = self.pos;
        self.eat(b'-');
        // A leading zero stands alone; a digit after it is a stray token.
        if !self.eat(b'0') {
            self.digits()?;
        }
        let mut integer = true;
        if self.eat(b'.') {
            integer = false;
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            integer = false;
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            self.digits()?;
        }
        let text = &self.input[start..self.pos];
        if integer && let Ok(i) = text.parse() {
            return Ok(JsonNumber::Int(i));
        }
        match text.parse::<f64>() {
            Ok(f) if f.is_finite() => Ok(JsonNumber::Float(f)),
            _ => Err(self.error_at(start, "number out of range")),
        }
    }

    /// Consumes one or more ASCII digits.
    fn digits(&mut self) -> Result<(), JsonError> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error("expected a digit"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> JsonValue {
        parse_json(input).unwrap_or_else(|e| panic!("{input:?}: {e}"))
    }

    fn assert_rejected(inputs: &[&str]) {
        for input in inputs {
            assert!(parse_json(input).is_err(), "accepted {input:?}");
        }
    }

    fn error_position(input: &str) -> (usize, usize) {
        let err = parse_json(input).expect_err(input);
        (err.line, err.col)
    }

    fn string(s: &str) -> JsonValue {
        JsonValue::String(s.to_owned())
    }

    fn int(i: i64) -> JsonValue {
        JsonValue::Number(JsonNumber::Int(i))
    }

    fn float(f: f64) -> JsonValue {
        JsonValue::Number(JsonNumber::Float(f))
    }

    fn nested(depth: usize, open: &str, close: &str) -> String {
        format!("{}0{}", open.repeat(depth), close.repeat(depth))
    }

    #[test]
    fn parses_primitives_with_surrounding_whitespace() {
        assert_eq!(parse(" \t\r\n null \n"), JsonValue::Null);
        assert_eq!(parse("true"), JsonValue::Bool(true));
        assert_eq!(parse("false"), JsonValue::Bool(false));
        assert_eq!(parse("0"), int(0));
        assert_eq!(parse("-17"), int(-17));
        assert_eq!(parse("2.5"), float(2.5));
        assert_eq!(parse(r#""hi""#), string("hi"));
        assert_eq!(parse(r#""""#), string(""));
    }

    #[test]
    fn parses_nested_containers() {
        let doc = parse(r#"{"a": [1, {"b": null}, []], "c": {}}"#);
        let a = doc.get("a").and_then(JsonValue::as_array).unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], int(1));
        assert!(a[1].get("b").unwrap().is_null());
        assert_eq!(a[2], JsonValue::Array(Vec::new()));
        let c = doc.get("c").and_then(JsonValue::as_object).unwrap();
        assert!(c.is_empty());
    }

    #[test]
    fn keeps_last_value_of_duplicate_key() {
        let doc = parse(r#"{"k": 1, "k": 2}"#);
        assert_eq!(doc.get("k"), Some(&int(2)));
        assert_eq!(doc.as_object().unwrap().len(), 1);
    }

    #[test]
    fn keeps_large_integers_exact() {
        assert_eq!(parse("9007199254740993").as_i64(), Some(9007199254740993));
        assert_eq!(parse("-9223372036854775808").as_i64(), Some(i64::MIN));
        assert_eq!(parse("9223372036854775807").as_i64(), Some(i64::MAX));
        assert_eq!(
            parse("9223372036854775808"),
            float(9_223_372_036_854_775_808.0)
        );
    }

    #[test]
    fn parses_fractions_and_exponents_as_floats() {
        assert_eq!(parse("1e3"), float(1000.0));
        assert_eq!(parse("1E+3"), float(1000.0));
        assert_eq!(parse("-2.5e-2"), float(-0.025));
        assert_eq!(parse("60.0"), float(60.0));
    }

    #[test]
    fn rejects_non_finite_numbers() {
        assert_rejected(&["1e400", "-1e400", "NaN", "Infinity", "-Infinity"]);
    }

    #[test]
    fn rejects_malformed_numbers() {
        assert_rejected(&["01", "-01", "1.", ".5", "+1", "-", "1e", "1e+", "0x10"]);
    }

    #[test]
    fn decodes_escapes_and_surrogate_pairs() {
        assert_eq!(
            parse(r#""\" \\ \/ \b \f \n \r \t""#),
            string("\" \\ / \u{8} \u{c} \n \r \t")
        );
        assert_eq!(parse(r#""\u0041\u00e9\u20AC""#), string("Aé€"));
        assert_eq!(parse(r#""\uD83D\uDE00""#), string("😀"));
        assert_eq!(parse("\"жё 😀\""), string("жё 😀"));
        assert_eq!(parse(r#""a\u0000b""#), string("a\0b"));
    }

    #[test]
    fn rejects_lone_surrogates_and_bad_escapes() {
        assert_rejected(&[
            r#""\uD83D""#,
            r#""\uD83D x""#,
            r#""\uD83D\n""#,
            r#""\uD83D\u0041""#,
            r#""\uD83D\uD83D""#,
            r#""\uDE00""#,
            r#""\u12""#,
            r#""\u12G4""#,
            r#""\u+123""#,
            r#""\x41""#,
            r#""\"#,
        ]);
    }

    #[test]
    fn rejects_unescaped_control_characters() {
        assert_rejected(&["\"a\nb\"", "\"a\tb\"", "\"\u{0}\"", "\"\u{1f}\""]);
    }

    #[test]
    fn rejects_malformed_documents() {
        assert_rejected(&[
            "",
            "   ",
            "nul",
            "True",
            "[1,]",
            "[1 2]",
            "[1",
            "{",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{a: 1}",
            "{'a': 1}",
            "\"open",
            "// comment\n1",
            "\u{feff}1",
        ]);
    }

    #[test]
    fn rejects_trailing_tokens() {
        assert_rejected(&["1 2", "{} {}", "[]]", "null,", "truex"]);
    }

    #[test]
    fn limits_nesting_depth() {
        for (open, close) in [("[", "]"), (r#"{"k":"#, "}")] {
            assert!(parse_json(&nested(128, open, close)).is_ok());
            let err = parse_json(&nested(129, open, close)).unwrap_err();
            assert!(err.message.contains("depth"), "{err}");
        }
        assert_rejected(&[&"[".repeat(100_000)]);
    }

    #[test]
    fn depth_counts_open_containers_not_siblings() {
        let many = format!("[{}]", vec!["[]"; 500].join(","));
        assert!(parse_json(&many).is_ok());
    }

    #[test]
    fn reports_line_and_column_of_errors() {
        assert_eq!(error_position(""), (1, 1));
        assert_eq!(error_position("[1,]"), (1, 4));
        assert_eq!(error_position("{\n  \"a\": x\n}"), (2, 8));
        assert_eq!(error_position("1\n\n  2"), (3, 3));
        // Columns count characters, not UTF-8 bytes.
        assert_eq!(error_position("[\"жё\" 1]"), (1, 7));
    }

    #[test]
    fn displays_error_with_position() {
        let err = parse_json("[1,]").unwrap_err();
        let shown = err.to_string();
        assert!(shown.contains(&err.message), "{shown}");
        assert!(shown.contains("line 1, column 4"), "{shown}");
    }

    #[test]
    fn accessors_return_none_for_other_types() {
        let null = JsonValue::Null;
        assert!(null.is_null());
        assert_eq!(null.as_bool(), None);
        assert_eq!(null.as_i64(), None);
        assert_eq!(null.as_u64(), None);
        assert_eq!(null.as_f64(), None);
        assert_eq!(null.as_str(), None);
        assert_eq!(null.as_array(), None);
        assert_eq!(null.as_object(), None);
        assert_eq!(null.get("k"), None);
        assert!(!int(0).is_null());
    }

    #[test]
    fn number_accessors_never_truncate() {
        assert_eq!(parse("true").as_bool(), Some(true));
        assert_eq!(parse(r#""s""#).as_str(), Some("s"));
        assert_eq!(parse("7").as_u64(), Some(7));
        assert_eq!(parse("7").as_f64(), Some(7.0));
        assert_eq!(parse("-7").as_u64(), None);
        assert_eq!(parse("7.0").as_i64(), None);
        assert_eq!(parse("7.0").as_u64(), None);
        assert_eq!(parse("7.5").as_f64(), Some(7.5));
    }
}
