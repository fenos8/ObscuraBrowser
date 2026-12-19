use url::Url;

pub fn normalize_address(input: &str, search_provider: &str) -> Option<String> {
    let value = input.trim();
    if value.is_empty() {
        return None;
    }

    if let Ok(parsed) = Url::parse(value) {
        match parsed.scheme() {
            "http" | "https" => {
                // Never navigate to or persist credentials embedded in a URL.
                if !parsed.username().is_empty() || parsed.password().is_some() {
                    return None;
                }
                return Some(parsed.to_string());
            }
            "about" if value == "about:blank" => return Some(value.to_owned()),
            _ => {}
        }
    }

    if !value.chars().any(char::is_whitespace)
        && (value.contains('.') || value.starts_with("localhost") || value.starts_with("127.0.0.1"))
        && !value.contains("://")
    {
        let candidate = format!("https://{value}");
        if let Ok(parsed) = Url::parse(&candidate) {
            if !parsed.username().is_empty() || parsed.password().is_some() {
                return None;
            }
            return Some(candidate);
        }
    }

    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("q", value)
        .finish();
    let search_base = match search_provider {
        "duckduckgo" => "https://duckduckgo.com/",
        "bing" => "https://www.bing.com/search",
        _ => "https://www.google.com/search",
    };
    Some(format!("{search_base}?{encoded}"))
}

#[cfg(test)]
mod tests {
    use super::normalize_address;

    #[test]
    fn keeps_http_and_https_addresses() {
        assert_eq!(
            normalize_address("https://example.com/path", "google"),
            Some("https://example.com/path".to_owned())
        );
        assert_eq!(
            normalize_address("http://example.com", "google"),
            Some("http://example.com/".to_owned())
        );
    }

    #[test]
    fn adds_https_to_bare_domains() {
        assert_eq!(
            normalize_address("example.com", "google"),
            Some("https://example.com".to_owned())
        );
    }

    #[test]
    fn rejects_urls_with_embedded_credentials() {
        assert_eq!(
            normalize_address("https://alice:secret@example.com/private", "google"),
            None
        );
        assert_eq!(
            normalize_address("https://alice@example.com/private", "google"),
            None
        );
        assert_eq!(
            normalize_address("alice:secret@example.com", "google"),
            None
        );
        assert_eq!(normalize_address("alice@example.com", "google"), None);
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(
            normalize_address("hello world", "google"),
            Some("https://www.google.com/search?q=hello+world".to_owned())
        );
    }

    #[test]
    fn does_not_allow_script_urls() {
        let result = normalize_address("javascript:alert(1)", "google").unwrap();
        assert!(result.starts_with("https://www.google.com/search?q="));
    }

    #[test]
    fn supports_alternate_search_providers() {
        assert_eq!(
            normalize_address("hello world", "duckduckgo"),
            Some("https://duckduckgo.com/?q=hello+world".to_owned())
        );
        assert_eq!(
            normalize_address("hello world", "bing"),
            Some("https://www.bing.com/search?q=hello+world".to_owned())
        );
    }

    #[test]
    fn ignores_empty_input() {
        assert_eq!(normalize_address("   ", "google"), None);
    }
}
