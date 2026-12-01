//! Input validation for sender rules.
//!
//! Matching itself lives in SQL (see `BLOCKED_MATCH` in `db`), so a rule can
//! never mean one thing to the cache and another to the list. This module only
//! decides whether the text a person typed may become a rule: an address
//! ("name@example.com") or a domain ("example.com", "@example.com").
//!
//! The plain-text twin of this file is `src/components/mail/block-pattern.ts`;
//! keep the two in step. It uses the first `@` as the separator, exactly like
//! the SQL `instr()` expression, so an address with two `@` signs is rejected
//! here and can never be interpreted two ways.

/// The first label of a consumer mailbox domain. Blocking one of these would
/// hide mail from everybody at Gmail, Outlook, Yahoo, and so on, so the rule is
/// refused. Keyed on the first label, which also covers regional variants such
/// as `yahoo.co.uk` and `hotmail.fr`.
pub const PUBLIC_MAIL_DOMAINS: [&str; 18] = [
    "gmail",
    "googlemail",
    "outlook",
    "hotmail",
    "live",
    "msn",
    "yahoo",
    "ymail",
    "icloud",
    "me",
    "proton",
    "protonmail",
    "aol",
    "gmx",
    "zoho",
    "yandex",
    "qq",
    "163",
];

/// Characters that would change the meaning of an address or a domain.
const FORBIDDEN: [char; 6] = ['<', '>', '"', ',', ';', '\\'];

/// `"Name <A@B.com>"` → `"a@b.com"`.
///
/// Only the text inside the angle brackets survives; a bare address is trimmed
/// and lowercased. `None` means there was nothing to keep.
pub fn normalize_address(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let value = match (trimmed.rfind('<'), trimmed.rfind('>')) {
        (Some(start), Some(end)) if end > start => &trimmed[start + 1..end],
        _ => trimmed,
    };
    let value = value.trim().to_ascii_lowercase();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// The domain part of an address: everything after the **first** `@`.
///
/// The SQL matcher uses `instr()`, which finds the first `@`, so this function
/// must agree with it rather than with the last `@`.
pub fn domain_of(address: &str) -> Option<&str> {
    let (_, domain) = address.split_once('@')?;
    if domain.is_empty() {
        None
    } else {
        Some(domain)
    }
}

/// Validates one address and returns it lowercased.
///
/// Rejects display names, whitespace, list separators, a missing local part or
/// domain, and more than one `@` (which the SQL matcher would read differently
/// from a person).
pub fn parse_address(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("Enter an email address.".into());
    }
    if value.chars().any(char::is_whitespace) || value.chars().any(char::is_control) {
        return Err("An address cannot contain spaces.".into());
    }
    if value.chars().any(|character| FORBIDDEN.contains(&character)) {
        return Err("That is not a valid email address.".into());
    }

    let address = value.to_ascii_lowercase();
    if address.len() > 254 {
        return Err("That address is too long.".into());
    }

    let mut parts = address.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return Err("Enter an address with one @, or a domain.".into());
    }
    if local.is_empty() || domain.is_empty() {
        return Err("Enter an address like name@example.com.".into());
    }
    if !local
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "._%+-".contains(character))
    {
        return Err("That is not a valid email address.".into());
    }
    parse_domain(domain)?;

    Ok(address)
}

/// Validates a domain and returns it lowercased, without a leading `@`.
pub fn parse_domain(raw: &str) -> Result<String, String> {
    let value = raw.trim().trim_start_matches('@').trim().to_ascii_lowercase();
    if value.is_empty() {
        return Err("Enter a domain like example.com.".into());
    }
    if value.len() > 253 {
        return Err("That domain is too long.".into());
    }
    if value.chars().any(char::is_whitespace)
        || value.chars().any(char::is_control)
        || value.chars().any(|character| {
            FORBIDDEN.contains(&character) || character == '@'
        })
    {
        return Err("That is not a valid domain.".into());
    }
    if !value.contains('.') || value.starts_with('.') || value.ends_with('.') || value.contains("..")
    {
        return Err("Enter a domain like example.com.".into());
    }
    if !value
        .split('.')
        .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
    {
        return Err("That is not a valid domain.".into());
    }
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '.')
    {
        return Err("That is not a valid domain.".into());
    }

    Ok(value)
}

/// Whether a domain belongs to a public mailbox provider.
pub fn is_public_mail_domain(domain: &str) -> bool {
    let domain = domain
        .trim()
        .trim_start_matches('@')
        .to_ascii_lowercase();
    let first = domain.split('.').next().unwrap_or("");
    PUBLIC_MAIL_DOMAINS.contains(&first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_a_display_name_and_case() {
        assert_eq!(
            normalize_address("  Sara Ali <Sara@Example.com> ").as_deref(),
            Some("sara@example.com")
        );
        assert_eq!(
            normalize_address("sara@example.com").as_deref(),
            Some("sara@example.com")
        );
        assert_eq!(normalize_address("   "), None);
    }

    #[test]
    fn a_valid_address_is_accepted_and_lowercased() {
        assert_eq!(
            parse_address("  Name@Example.COM ").expect("valid address"),
            "name@example.com"
        );
        assert_eq!(
            parse_address("first.last+tag@sub.example.co.uk").expect("valid address"),
            "first.last+tag@sub.example.co.uk"
        );
    }

    #[test]
    fn a_display_name_or_a_list_is_refused_before_normalizing() {
        assert!(parse_address("Sara <sara@example.com>").is_err());
        assert!(parse_address("a@example.com, b@example.com").is_err());
        assert!(parse_address("a@example.com; b@example.com").is_err());
        assert!(parse_address("a b@example.com").is_err());
    }

    #[test]
    fn an_address_with_two_at_signs_is_refused() {
        // The SQL matcher reads the first `@`; a second one would make the
        // domain means two different things, so it never becomes a rule.
        assert!(parse_address("a@b@example.com").is_err());
    }

    #[test]
    fn incomplete_addresses_are_refused() {
        assert!(parse_address("").is_err());
        assert!(parse_address("sara").is_err());
        assert!(parse_address("@example.com").is_err());
        assert!(parse_address("sara@").is_err());
        assert!(parse_address("sara@example").is_err());
        assert!(parse_address("sara@.example.com").is_err());
        assert!(parse_address("sara@example..com").is_err());
    }

    #[test]
    fn domains_accept_the_bare_and_at_forms() {
        assert_eq!(parse_domain("Example.com").expect("bare"), "example.com");
        assert_eq!(parse_domain("@Example.com").expect("at form"), "example.com");
        assert!(parse_domain("example").is_err());
        assert!(parse_domain("@").is_err());
        assert!(parse_domain("-example.com").is_err());
        assert!(parse_domain("example@com").is_err());
        assert!(parse_domain("example .com").is_err());
    }

    #[test]
    fn the_domain_is_read_after_the_first_at_sign() {
        assert_eq!(domain_of("sara@example.com"), Some("example.com"));
        // The SQL `instr()` finds the first `@`, so this is what it would match.
        assert_eq!(domain_of("a@b@example.com"), Some("b@example.com"));
        assert_eq!(domain_of("sara"), None);
        assert_eq!(domain_of("sara@"), None);
    }

    #[test]
    fn public_mail_domains_are_recognized_in_every_region() {
        for domain in [
            "gmail.com",
            "googlemail.com",
            "outlook.com",
            "hotmail.fr",
            "yahoo.co.uk",
            "outlook.sa",
            "icloud.com",
            "proton.me",
            "protonmail.com",
            "yandex.ru",
            "qq.com",
        ] {
            assert!(is_public_mail_domain(domain), "{domain} should be public");
        }
        for domain in ["example.com", "company.co", "trip.com"] {
            assert!(
                !is_public_mail_domain(domain),
                "{domain} should not be public"
            );
        }
    }
}
