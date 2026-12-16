use url::Url;

pub fn normalize_address(input: &str) -> Option<String> {
    let value = input.trim();
    if value.is_empty() {
        return None;
    }

    if let Ok(parsed) = Url::parse(value) {
        match parsed.scheme() {
            "http" | "https" => return Some(parsed.to_string()),
            "about" if value == "about:blank" => return Some(value.to_owned()),
            _ => {}
        }
    }

    if !value.chars().any(char::is_whitespace)
        && (value.contains('.')
            || value.starts_with("localhost")
            || value.starts_with("127.0.0.1"))
        && !value.contains("://")
    {
        return Some(format!("https://{value}"));
    }

    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("q", value)
        .finish();
    Some(format!("https://www.google.com/search?{encoded}"))
}

#[cfg(test)]
mod tests {
    use super::normalize_address;

    #[test]
    fn keeps_http_and_https_addresses() {
        assert_eq!(
            normalize_address("https://example.com/path"),
            Some("https://example.com/path".to_owned())
        );
        assert_eq!(
            normalize_address("http://example.com"),
            Some("http://example.com/".to_owned())
        );
    }

    #[test]
    fn adds_https_to_bare_domains() {
        assert_eq!(
            normalize_address("example.com"),
            Some("https://example.com".to_owned())
        );
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(
            normalize_address("hello world"),
            Some("https://www.google.com/search?q=hello+world".to_owned())
        );
    }

    #[test]
    fn does_not_allow_script_urls() {
        let result = normalize_address("javascript:alert(1)").unwrap();
        assert!(result.starts_with("https://www.google.com/search?q="));
    }

    #[test]
    fn ignores_empty_input() {
        assert_eq!(normalize_address("   "), None);
    }
}
