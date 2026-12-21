//! Minimal JSON parser for GitHub Releases API payloads.

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct GithubRelease {
    pub tag_name: String,
    pub html_url: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<ReleaseAsset>,
}

pub(super) fn parse_release(input: &str) -> Result<GithubRelease, String> {
    let mut parser = Parser::new(input);
    parser.expect(b'{')?;
    let mut release = GithubRelease::default();
    parser.parse_object_fields(|key, p| match key.as_str() {
        "tag_name" => {
            release.tag_name = p.parse_string()?;
            Ok(())
        }
        "html_url" => {
            release.html_url = p.parse_string()?;
            Ok(())
        }
        "draft" => {
            release.draft = p.parse_bool()?;
            Ok(())
        }
        "prerelease" => {
            release.prerelease = p.parse_bool()?;
            Ok(())
        }
        "assets" => {
            release.assets = p.parse_assets()?;
            Ok(())
        }
        _ => p.skip_value(),
    })?;
    Ok(release)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, expected: u8) -> Result<(), String> {
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            _ => Err(format!(
                "Invalid release metadata (expected '{}')",
                expected as char
            )),
        }
    }

    fn parse_object_fields(
        &mut self,
        mut on_field: impl FnMut(String, &mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            let key = self.parse_string()?;
            self.expect(b':')?;
            on_field(key, self)?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err("Invalid release metadata object".into()),
            }
        }
    }

    fn parse_assets(&mut self) -> Result<Vec<ReleaseAsset>, String> {
        self.expect(b'[')?;
        let mut assets = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(assets);
        }
        loop {
            self.expect(b'{')?;
            let mut asset = ReleaseAsset::default();
            self.parse_object_fields(|key, p| match key.as_str() {
                "name" => {
                    asset.name = p.parse_string()?;
                    Ok(())
                }
                "browser_download_url" => {
                    asset.download_url = p.parse_string()?;
                    Ok(())
                }
                "size" => {
                    asset.size = p.parse_u64()?;
                    Ok(())
                }
                _ => p.skip_value(),
            })?;
            assets.push(asset);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(assets);
                }
                _ => return Err("Invalid release assets list".into()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                let Some(&esc) = self.bytes.get(self.pos) else {
                    return Err("Unterminated escape in release metadata".into());
                };
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                        {
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if (0xDC00..=0xDFFF).contains(&low) {
                                let combined = 0x10000
                                    + (((u32::from(code) - 0xD800) << 10)
                                        | (u32::from(low) - 0xDC00));
                                if let Some(ch) = char::from_u32(combined) {
                                    out.push(ch);
                                }
                            }
                        } else if let Some(ch) = char::from_u32(u32::from(code)) {
                            out.push(ch);
                        }
                    }
                    _ => return Err("Unsupported escape in release metadata".into()),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                let start = self.pos - 1;
                let rest = std::str::from_utf8(&self.bytes[start..])
                    .map_err(|_| "Invalid UTF-8 in release metadata".to_owned())?;
                let ch = rest
                    .chars()
                    .next()
                    .ok_or_else(|| "Unexpected end of UTF-8 string".to_owned())?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        Err("Unterminated string in release metadata".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "Short unicode escape in release metadata".to_owned())?;
        self.pos += 4;
        let text = std::str::from_utf8(slice).map_err(|_| "Invalid unicode escape".to_owned())?;
        u16::from_str_radix(text, 16).map_err(|_| "Invalid unicode escape".to_owned())
    }

    fn parse_bool(&mut self) -> Result<bool, String> {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err("Expected boolean in release metadata".into())
        }
    }

    fn parse_u64(&mut self) -> Result<u64, String> {
        self.skip_ws();
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err("Expected integer in release metadata".into());
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Invalid integer".to_owned())?;
        text.parse::<u64>()
            .map_err(|_| "Integer overflow in release metadata".to_owned())
    }

    fn skip_value(&mut self) -> Result<(), String> {
        match self.peek() {
            Some(b'"') => {
                let _ = self.parse_string()?;
                Ok(())
            }
            Some(b'{') => {
                self.pos += 1;
                self.parse_object_fields(|_, p| p.skip_value())
            }
            Some(b'[') => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.skip_value()?;
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        _ => return Err("Invalid array in release metadata".into()),
                    }
                }
            }
            Some(b't') => {
                let _ = self.parse_bool()?;
                Ok(())
            }
            Some(b'f') => {
                let _ = self.parse_bool()?;
                Ok(())
            }
            Some(b'n') => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(())
                } else {
                    Err("Invalid literal in release metadata".into())
                }
            }
            Some(b'-' | b'0'..=b'9') => {
                while let Some(&b) = self.bytes.get(self.pos) {
                    if matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Ok(())
            }
            _ => Err("Unexpected token in release metadata".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_release_payload_with_nested_fields_and_assets() {
        let payload = r#"{
            "url": "https://api.github.com/repos/SanzharKuandyk/insomnia/releases/1",
            "html_url": "https://github.com/SanzharKuandyk/insomnia/releases/tag/v0.2.1",
            "tag_name": "v0.2.1",
            "draft": false,
            "prerelease": false,
            "author": { "login": "SanzharKuandyk", "id": 123, "site_admin": false },
            "body": "Fixes \"quotes\" and\nnewlines \u2014 smooth!",
            "assets": [
                {
                    "name": "Insomnia-0.2.1-windows-x64-setup.exe",
                    "size": 14829104,
                    "uploader": { "id": 1 },
                    "browser_download_url": "https://github.com/SanzharKuandyk/insomnia/releases/download/v0.2.1/Insomnia-0.2.1-windows-x64-setup.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "size": 192,
                    "browser_download_url": "https://github.com/SanzharKuandyk/insomnia/releases/download/v0.2.1/SHA256SUMS.txt"
                }
            ]
        }"#;
        let parsed = parse_release(payload).unwrap();
        assert_eq!(parsed.tag_name, "v0.2.1");
        assert!(!parsed.draft);
        assert!(!parsed.prerelease);
        assert_eq!(parsed.assets.len(), 2);
        assert_eq!(
            parsed.assets[0].name,
            "Insomnia-0.2.1-windows-x64-setup.exe"
        );
        assert_eq!(parsed.assets[0].size, 14_829_104);
        assert_eq!(parsed.assets[1].name, "SHA256SUMS.txt");
    }
}
