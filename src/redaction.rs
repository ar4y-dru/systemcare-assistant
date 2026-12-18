use serde_json::Value;
use std::env;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Redactor {
    username: Option<String>,
    hostname: Option<String>,
    home: Option<String>,
    replacements: usize,
}

impl Redactor {
    pub fn new() -> Self {
        let home = env::var_os("HOME")
            .map(|value| value.to_string_lossy().into_owned())
            .filter(|value| Path::new(value).is_absolute() && value != "/");
        let username = env::var("USER")
            .ok()
            .filter(|value| value.len() >= 3)
            .or_else(|| {
                home.as_deref()
                    .and_then(|path| Path::new(path).file_name())
                    .map(|value| value.to_string_lossy().into_owned())
                    .filter(|value| value.len() >= 3)
            });
        let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| value.len() >= 3 && value != "localhost");
        Self {
            username,
            hostname,
            home,
            replacements: 0,
        }
    }

    #[cfg(test)]
    fn with_tokens(username: Option<&str>, hostname: Option<&str>, home: Option<&str>) -> Self {
        Self {
            username: username.map(str::to_owned),
            hostname: hostname.map(str::to_owned),
            home: home.map(str::to_owned),
            replacements: 0,
        }
    }

    pub fn replacements(&self) -> usize {
        self.replacements
    }

    pub fn redact_value(&mut self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.redact(text),
            Value::Array(items) => {
                for item in items {
                    self.redact_value(item);
                }
            }
            Value::Object(fields) => {
                for item in fields.values_mut() {
                    self.redact_value(item);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    pub fn redact(&mut self, input: &str) -> String {
        let mut output = input.to_owned();
        let (result, count) = replace_urls(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_pem_private_keys(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_secret_assignments(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_home_paths(&output);
        output = result;
        self.replacements += count;
        if let Some(home) = &self.home {
            let (result, count) = replace_exact(&output, home, "[REDACTED_HOME]", TokenKind::Path);
            output = result;
            self.replacements += count;
        }
        let (result, count) = replace_mac_addresses(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_uuids(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_emails(&output);
        output = result;
        self.replacements += count;
        if let Some(hostname) = &self.hostname {
            let (result, count) =
                replace_exact(&output, hostname, "[REDACTED_HOST]", TokenKind::Host);
            output = result;
            self.replacements += count;
        }
        if let Some(username) = &self.username {
            let (result, count) =
                replace_exact(&output, username, "[REDACTED_USER]", TokenKind::User);
            output = result;
            self.replacements += count;
        }
        let (result, count) = replace_ipv6_addresses(&output);
        output = result;
        self.replacements += count;
        let (result, count) = replace_ipv4_addresses(&output);
        output = result;
        self.replacements += count;
        output
    }
}

#[derive(Clone, Copy)]
enum TokenKind {
    Host,
    User,
    Path,
}

impl TokenKind {
    fn is_identifier(self, byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
            || byte == b'_'
            || byte == b'-'
            || matches!(self, Self::Host | Self::User) && byte == b'.'
    }
}

fn replace_exact(input: &str, token: &str, replacement: &str, kind: TokenKind) -> (String, usize) {
    if token.is_empty() || token == replacement {
        return (input.to_owned(), 0);
    }
    let bytes = input.as_bytes();
    let needle = token.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut search = 0;
    let mut count = 0;
    while search + needle.len() <= bytes.len() {
        let Some(relative) = input[search..].find(token) else {
            break;
        };
        let start = search + relative;
        let end = start + needle.len();
        let left_ok = start == 0 || !kind.is_identifier(bytes[start - 1]);
        let right_ok = end == bytes.len() || !kind.is_identifier(bytes[end]);
        if left_ok && right_ok && &bytes[start..end] == needle {
            output.push_str(&input[cursor..start]);
            output.push_str(replacement);
            cursor = end;
            search = end;
            count += 1;
        } else {
            search = start + 1;
        }
    }
    if count == 0 {
        return (input.to_owned(), 0);
    }
    output.push_str(&input[cursor..]);
    (output, count)
}

fn replace_with_spans(input: &str, spans: Vec<(usize, usize, &'static str)>) -> (String, usize) {
    if spans.is_empty() {
        return (input.to_owned(), 0);
    }
    let count = spans.len();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    for (start, end, replacement) in spans {
        if start < cursor {
            continue;
        }
        output.push_str(&input[cursor..start]);
        output.push_str(replacement);
        cursor = end;
    }
    output.push_str(&input[cursor..]);
    (output, count)
}

fn replace_urls(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] != b"://" {
            i += 1;
            continue;
        }
        let mut start = i;
        while start > 0 && bytes[start - 1].is_ascii_alphabetic() {
            start -= 1;
        }
        if start == i {
            i += 3;
            continue;
        }
        let mut end = i + 3;
        while end < bytes.len() {
            let byte = bytes[end];
            if byte.is_ascii_whitespace()
                || matches!(byte, b'"' | b'\'' | b'<' | b'>' | b')' | b']' | b'}' | b',')
            {
                break;
            }
            end += 1;
        }
        spans.push((start, end, "[REDACTED_URL]"));
        i = end;
    }
    replace_with_spans(input, spans)
}

fn replace_pem_private_keys(input: &str) -> (String, usize) {
    const BEGIN: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    const MARKER: &str = "-----";
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut search = 0;
    let mut count = 0;
    while let Some(relative) = input[search..].find(BEGIN) {
        let start = search + relative;
        let Some(header_relative) = input[start + BEGIN.len()..].find(MARKER) else {
            break;
        };
        let header_end = start + BEGIN.len() + header_relative;
        let header = &input[start + BEGIN.len()..header_end];
        if !header.contains("PRIVATE KEY") {
            search = header_end + MARKER.len();
            continue;
        }
        let body_start = header_end + MARKER.len();
        let Some(end_relative) = input[body_start..].find(END) else {
            search = body_start;
            continue;
        };
        let footer_start = body_start + end_relative;
        let Some(footer_relative) = input[footer_start + END.len()..].find(MARKER) else {
            search = footer_start + END.len();
            continue;
        };
        let end = footer_start + END.len() + footer_relative + MARKER.len();
        output.push_str(&input[cursor..start]);
        output.push_str("[REDACTED_PRIVATE_KEY]");
        cursor = end;
        search = end;
        count += 1;
    }
    if count == 0 {
        return (input.to_owned(), 0);
    }
    output.push_str(&input[cursor..]);
    (output, count)
}
fn is_secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "pwd",
        "token",
        "secret",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "credential",
        "private_key",
        "session_id",
    ]
    .iter()
    .any(|needle| key == *needle || key.contains(needle))
}

fn key_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn quoted_value_end(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == quote || bytes[i] == b'\n' || bytes[i] == b'\r' {
            return i;
        }
        i += 1;
    }
    i
}

fn replace_secret_assignments(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut i = 0;
    let mut count = 0;
    while i < bytes.len() {
        if i > 0 && key_byte(bytes[i - 1]) && key_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let mut key_start = i;
        let mut key_end = i;
        if matches!(bytes[i], b'"' | b'\'') {
            key_start += 1;
            key_end = key_start;
            while key_end < bytes.len() && key_byte(bytes[key_end]) {
                key_end += 1;
            }
            if key_end == key_start || key_end >= bytes.len() || bytes[key_end] != bytes[i] {
                i += 1;
                continue;
            }
            key_end += 1;
        } else {
            while key_end < bytes.len() && key_byte(bytes[key_end]) {
                key_end += 1;
            }
            if key_end == key_start || !is_secret_key(&input[key_start..key_end]) {
                i += 1;
                continue;
            }
        }
        let key = if matches!(bytes[i], b'"' | b'\'') {
            &input[key_start..key_end - 1]
        } else {
            &input[key_start..key_end]
        };
        if !is_secret_key(key) {
            i += 1;
            continue;
        }
        let mut separator = key_end;
        while separator < bytes.len() && bytes[separator].is_ascii_whitespace() {
            separator += 1;
        }
        if separator >= bytes.len() || !matches!(bytes[separator], b'=' | b':') {
            i = key_end;
            continue;
        }
        let mut value_start = separator + 1;
        while value_start < bytes.len()
            && bytes[value_start].is_ascii_whitespace()
            && !matches!(bytes[value_start], b'\n' | b'\r')
        {
            value_start += 1;
        }
        if value_start >= bytes.len() || matches!(bytes[value_start], b'\n' | b'\r') {
            i = value_start;
            continue;
        }
        let line_sensitive = key.to_ascii_lowercase().contains("authorization")
            || key.to_ascii_lowercase().contains("cookie");
        let value_end = if matches!(bytes[value_start], b'"' | b'\'') {
            quoted_value_end(bytes, value_start)
        } else {
            let mut end = value_start;
            while end < bytes.len()
                && !matches!(bytes[end], b'\n' | b'\r' | b',' | b';' | b'}' | b']')
                && (line_sensitive || !bytes[end].is_ascii_whitespace())
            {
                end += 1;
            }
            while end > value_start && bytes[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            end
        };
        if value_end > value_start {
            output.push_str(&input[cursor..value_start]);
            output.push_str("[REDACTED_SECRET]");
            cursor = value_end;
            count += 1;
            i = value_end;
        } else {
            i = value_end.max(value_start + 1);
        }
    }
    if count == 0 {
        return (input.to_owned(), 0);
    }
    output.push_str(&input[cursor..]);
    (output, count)
}

fn username_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn replace_home_paths(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut i = 0;
    let mut count = 0;
    while i < bytes.len() {
        let prefix = ["/home/", "/Users/", "/var/home/", "/run/user/"]
            .into_iter()
            .find(|prefix| bytes[i..].starts_with(prefix.as_bytes()));
        if let Some(prefix) = prefix {
            let start = i + prefix.len();
            let mut end = start;
            if prefix == "/run/user/" {
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
            } else {
                while end < bytes.len() && username_byte(bytes[end]) {
                    end += 1;
                }
            }
            if end > start {
                output.push_str(&input[cursor..i]);
                output.push_str("[REDACTED_HOME]");
                cursor = end;
                i = end;
                count += 1;
                continue;
            }
        }
        if bytes[i..].starts_with(b"/root") {
            let end = i + 5;
            let boundary = end == bytes.len() || !username_byte(bytes[end]);
            if boundary {
                output.push_str(&input[cursor..i]);
                output.push_str("[REDACTED_HOME]");
                cursor = end;
                i = end;
                count += 1;
                continue;
            }
        }
        i += 1;
    }
    if count == 0 {
        return (input.to_owned(), 0);
    }
    output.push_str(&input[cursor..]);
    (output, count)
}

fn hex_pair(bytes: &[u8], position: usize) -> bool {
    position + 2 <= bytes.len()
        && bytes[position].is_ascii_hexdigit()
        && bytes[position + 1].is_ascii_hexdigit()
}

fn replace_mac_addresses(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i + 17 <= bytes.len() {
        let left_ok = i == 0 || !bytes[i - 1].is_ascii_hexdigit();
        if !left_ok || !hex_pair(bytes, i) {
            i += 1;
            continue;
        }
        let separator = bytes[i + 2];
        if !matches!(separator, b':' | b'-') {
            i += 1;
            continue;
        }
        let matches = (1..6).all(|group| {
            let position = i + group * 3;
            bytes.get(position.wrapping_sub(1)) == Some(&separator) && hex_pair(bytes, position)
        });
        let end = i + 17;
        let right_ok = end == bytes.len()
            || (!bytes[end].is_ascii_hexdigit() && !matches!(bytes[end], b':' | b'-'));
        if matches && right_ok {
            spans.push((i, end, "[REDACTED_MAC]"));
            i = end;
        } else {
            i += 1;
        }
    }
    replace_with_spans(input, spans)
}

fn hex_at(bytes: &[u8], position: usize, length: usize) -> bool {
    position + length <= bytes.len()
        && bytes[position..position + length]
            .iter()
            .all(u8::is_ascii_hexdigit)
}

fn replace_uuids(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i + 36 <= bytes.len() {
        let left_ok = i == 0 || !bytes[i - 1].is_ascii_hexdigit();
        let valid = left_ok
            && hex_at(bytes, i, 8)
            && bytes[i + 8] == b'-'
            && hex_at(bytes, i + 9, 4)
            && bytes[i + 13] == b'-'
            && hex_at(bytes, i + 14, 4)
            && bytes[i + 18] == b'-'
            && hex_at(bytes, i + 19, 4)
            && bytes[i + 23] == b'-'
            && hex_at(bytes, i + 24, 12);
        let end = i + 36;
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_hexdigit();
        if valid && right_ok {
            spans.push((i, end, "[REDACTED_ID]"));
            i = end;
        } else {
            i += 1;
        }
    }
    replace_with_spans(input, spans)
}

fn email_local(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'.' | b'_'
                | b'%'
                | b'+'
                | b'-'
                | b'!'
                | b'#'
                | b'$'
                | b'&'
                | b'\''
                | b'*'
                | b'/'
                | b'='
                | b'?'
                | b'^'
                | b'`'
                | b'{'
                | b'|'
                | b'}'
                | b'~'
        )
}

fn replace_emails(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'@' || at == 0 || !email_local(bytes[at - 1]) {
            at += 1;
            continue;
        }
        let mut start = at;
        while start > 0 && email_local(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = at + 1;
        while end < bytes.len()
            && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'.' | b'-'))
        {
            end += 1;
        }
        let domain = &input[at + 1..end];
        let tld = domain.rsplit('.').next().unwrap_or_default();
        let domain_ok = domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains("..")
            && tld.len() >= 2
            && tld.bytes().all(|byte| byte.is_ascii_alphabetic());
        if start < at && domain_ok {
            spans.push((start, end, "[REDACTED_EMAIL]"));
            at = end;
        } else {
            at += 1;
        }
    }
    replace_with_spans(input, spans)
}

fn replace_ipv4_addresses(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit()
            || (i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'.'))
        {
            i += 1;
            continue;
        }
        let mut position = i;
        let mut groups = 0;
        let mut valid = true;
        while groups < 4 {
            let start = position;
            while position < bytes.len() && bytes[position].is_ascii_digit() {
                position += 1;
            }
            if position == start || position - start > 3 {
                valid = false;
                break;
            }
            groups += 1;
            if groups < 4 {
                if bytes.get(position) != Some(&b'.') {
                    valid = false;
                    break;
                }
                position += 1;
            }
        }
        let right_ok = position == bytes.len()
            || (!bytes[position].is_ascii_alphanumeric()
                && (bytes[position] != b'.'
                    || bytes
                        .get(position + 1)
                        .is_none_or(|byte| !byte.is_ascii_digit())));
        if valid && right_ok && input[i..position].parse::<Ipv4Addr>().is_ok() {
            spans.push((i, position, "[REDACTED_IP]"));
            i = position;
        } else {
            i += 1;
        }
    }
    replace_with_spans(input, spans)
}

fn replace_ipv6_addresses(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let candidate_start = bytes[i].is_ascii_hexdigit() || bytes[i] == b':';
        let left_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if !candidate_start || !left_ok {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < bytes.len() && (bytes[end].is_ascii_hexdigit() || bytes[end] == b':') {
            end += 1;
        }
        let candidate = &input[i..end];
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if candidate.matches(':').count() >= 2 && right_ok && candidate.parse::<Ipv6Addr>().is_ok()
        {
            spans.push((i, end, "[REDACTED_IP]"));
            i = end;
        } else {
            i += 1;
        }
    }
    replace_with_spans(input, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_identifiers_credentials_and_paths() {
        let mut redactor =
            Redactor::with_tokens(Some("alice"), Some("workstation"), Some("/home/alice"));
        let input = concat!(
            "alice@workstation reported code@example.com from 192.168.10.20 ",
            "and 2001:db8::42 via 00:11:22:33:44:55; uuid ",
            "123e4567-e89b-12d3-a456-426614174000; path /home/alice/private ",
            "and /var/home/bob/project; url https://alice:secret@example.com/private?token=abc; ",
            "password=hunter2 token: \"abc def\" Authorization: Bearer top-secret"
        );
        let output = redactor.redact(input);
        for secret in [
            "alice@workstation",
            "code@example.com",
            "192.168.10.20",
            "2001:db8::42",
            "00:11:22:33:44:55",
            "123e4567-e89b-12d3-a456-426614174000",
            "/home/alice",
            "/var/home/bob",
            "https://alice:secret@example.com/private?token=abc",
            "hunter2",
            "abc def",
            "top-secret",
        ] {
            assert!(
                !output.contains(secret),
                "secret leaked: {secret}\n{output}"
            );
        }
        for marker in [
            "[REDACTED_EMAIL]",
            "[REDACTED_IP]",
            "[REDACTED_MAC]",
            "[REDACTED_ID]",
            "[REDACTED_HOME]",
            "[REDACTED_URL]",
            "[REDACTED_SECRET]",
        ] {
            assert!(
                output.contains(marker),
                "missing marker: {marker}\n{output}"
            );
        }
        assert!(redactor.replacements() >= 12);
    }

    #[test]
    fn redacts_private_key_blocks() {
        let mut redactor = Redactor::with_tokens(None, None, None);
        let input = "before\n-----BEGIN OPENSSH PRIVATE KEY-----\nsecret-body\n-----END OPENSSH PRIVATE KEY-----\nafter";
        let output = redactor.redact(input);
        assert_eq!(output, "before\n[REDACTED_PRIVATE_KEY]\nafter");
        assert_eq!(redactor.replacements(), 1);
    }

    #[test]
    fn preserves_ordinary_times_versions_and_paths() {
        let mut redactor = Redactor::with_tokens(None, None, None);
        let input = "Время 09:30, версия 1.2.3, ядро 6.8.0, путь /usr/lib/os-release";
        let output = redactor.redact(input);
        assert_eq!(output, input);
        assert_eq!(redactor.replacements(), 0);
    }

    #[test]
    fn recursively_redacts_json_strings_only() {
        let mut redactor = Redactor::with_tokens(None, None, None);
        let mut value = serde_json::json!({
            "message": "connect 10.0.0.8",
            "nested": ["token=secret", {"id": "123e4567-e89b-12d3-a456-426614174000"}],
            "count": 2
        });
        redactor.redact_value(&mut value);
        assert_eq!(value["message"], "connect [REDACTED_IP]");
        assert_eq!(value["nested"][0], "token=[REDACTED_SECRET]");
        assert_eq!(value["nested"][1]["id"], "[REDACTED_ID]");
        assert_eq!(value["count"], 2);
    }
}
