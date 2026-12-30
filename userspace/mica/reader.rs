//! Read explicit data forms without evaluating them. Borrow tokens from the input.
use std::io::{Error, Result};

pub struct Reader<'a>(&'a str);

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self(text)
    }

    pub fn at(&mut self, token: &str) -> bool {
        self.space();
        self.0.starts_with(token)
    }

    pub fn finish(mut self) -> Result<()> {
        self.space();
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Error::other("trailing data"))
        }
    }

    fn space(&mut self) {
        self.0 = self.0.trim_ascii_start();
    }

    pub fn expect(&mut self, token: &str) -> Result<()> {
        self.space();
        self.0 = self
            .0
            .strip_prefix(token)
            .ok_or_else(|| Error::other(format!("expected {token}")))?;
        Ok(())
    }

    pub fn symbol(&mut self) -> Result<&'a str> {
        self.space();
        let n = self.0.bytes().take_while(u8::is_ascii_lowercase).count();
        let (symbol, rest) = self.0.split_at(n);
        if symbol.is_empty() || !rest.starts_with(|c: char| c.is_ascii_whitespace() || c == ')') {
            return Err(Error::other("expected a symbol"));
        }
        self.0 = rest;
        Ok(symbol)
    }

    pub fn string(&mut self) -> Result<&'a str> {
        self.expect("\"")?;
        let (value, rest) = self
            .0
            .split_once('"')
            .ok_or(Error::other("unterminated string"))?;
        self.0 = rest;
        Ok(value)
    }
}
