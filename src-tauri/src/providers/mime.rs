//! MIME helpers shared by the outgoing composer and the archive exporter.
//!
//! Both write RFC 2822 messages, so base64, RFC 2047 words, and CRLF handling
//! live here once instead of drifting between two writers.

use base64::Engine;

/// Base64 of UTF-8 text.
pub fn base64(value: &str) -> String {
    base64_bytes(value.as_bytes())
}

/// Base64 of raw bytes.
pub fn base64_bytes(value: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(value)
}

/// RFC 2047 encoded word for non-ASCII text; ASCII stays readable.
pub fn encoded_word(value: &str) -> String {
    if value.is_ascii() {
        value.to_string()
    } else {
        format!("=?UTF-8?B?{}?=", base64(value))
    }
}

/// A display name plus address, encoded when the name is not ASCII.
pub fn mailbox_header(name: &str, email: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        email.to_string()
    } else {
        format!("{} <{email}>", encoded_word(name))
    }
}

/// Normalizes every newline to CRLF, as MIME requires.
pub fn normalize_newlines(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// MIME body lines are wrapped at 76 characters.
pub fn wrap_base64(value: &str) -> String {
    let mut wrapped = String::with_capacity(value.len() + value.len() / 76 + 2);
    for (index, chunk) in value.as_bytes().chunks(76).enumerate() {
        if index > 0 {
            wrapped.push_str("\r\n");
        }
        wrapped.push_str(std::str::from_utf8(chunk).unwrap_or_default());
    }
    wrapped.push_str("\r\n");
    wrapped
}

/// Collapses a header value to one line so nothing can inject a header.
pub fn one_line(value: &str) -> String {
    value
        .replace(['\r', '\n'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_cannot_grow_a_second_line() {
        assert_eq!(one_line("Hello\r\nBcc: evil@example.com"), "Hello Bcc: evil@example.com");
    }

    #[test]
    fn base64_is_wrapped_at_seventy_six_characters() {
        let wrapped = wrap_base64(&base64_bytes(&[b'x'; 100]));
        for line in wrapped.trim_end().split("\r\n") {
            assert!(line.len() <= 76, "line was {} characters", line.len());
        }
    }

    #[test]
    fn non_ascii_names_become_encoded_words() {
        assert_eq!(encoded_word("Sarah"), "Sarah");
        assert!(encoded_word("سارة").starts_with("=?UTF-8?B?"));
    }
}
