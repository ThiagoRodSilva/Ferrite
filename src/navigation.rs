//! Normalização de entrada da barra de endereço.

use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};

pub const HOME_URL: &str = "https://lite.duckduckgo.com/lite/";
/// Busca padrão: HTML sem JS, que a engine Rust pura renderiza bem.
const SEARCH_PREFIX: &str = "https://lite.duckduckgo.com/lite/?q=";

/// Prefixo de busca: `FERRITE_SEARCH_URL` sobrescreve o padrão.
///
/// shortcut: o valor é usado como prefixo tal qual — deve terminar em `?q=`.
pub fn search_prefix() -> String {
    match std::env::var("FERRITE_SEARCH_URL") {
        Ok(url) if !url.is_empty() => url,
        _ => SEARCH_PREFIX.to_string(),
    }
}
const SCHEMES: [&str; 6] = [
    "http://",
    "https://",
    "file://",
    "data:",
    "about:",
    "view-source:",
];

/// Transforma o texto digitado em uma URL navegável.
///
/// Entrada vazia abre a home. URL com esquema conhecido passa direto.
/// Host plausível recebe `https://`. Qualquer outra coisa vira busca.
pub fn resolve(input: &str) -> String {
    let input = input.trim();
    if input.is_empty() {
        return HOME_URL.to_string();
    }

    if has_known_scheme(input) {
        return input.to_string();
    }

    if looks_like_host(input) {
        return format!("https://{input}");
    }

    let query = utf8_percent_encode(input, NON_ALPHANUMERIC);
    format!("{}{query}", search_prefix())
}

fn has_known_scheme(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    SCHEMES.iter().any(|scheme| lower.starts_with(scheme))
}

fn looks_like_host(input: &str) -> bool {
    if input.chars().any(char::is_whitespace) {
        return false;
    }

    let host = match input.split(['/', '?', '#']).next() {
        Some(host) if !host.is_empty() => host,
        _ => return false,
    };

    if host == "localhost" || host.starts_with("localhost:") || host.starts_with('[') {
        return true;
    }

    let host_without_port = match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };

    if host_without_port.is_empty() {
        return false;
    }

    if host_without_port.parse::<std::net::Ipv4Addr>().is_ok() {
        return true;
    }

    match host_without_port.rsplit_once('.') {
        Some((name, tld)) => {
            !name.is_empty()
                && tld.len() >= 2
                && tld.bytes().all(|b| b.is_ascii_alphabetic())
                && host_without_port
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_goes_home() {
        assert_eq!(resolve("  "), HOME_URL);
    }

    #[test]
    fn search_prefix_defaults_to_ddg_lite() {
        // `FERRITE_SEARCH_URL` não definida no ambiente de teste.
        assert_eq!(search_prefix(), "https://lite.duckduckgo.com/lite/?q=");
    }

    #[test]
    fn keeps_known_scheme() {
        assert_eq!(
            resolve("https://example.com/a?b=1"),
            "https://example.com/a?b=1"
        );
        assert_eq!(resolve("HTTP://EXAMPLE.COM"), "HTTP://EXAMPLE.COM");
        assert_eq!(resolve("about:blank"), "about:blank");
    }

    #[test]
    fn adds_https_to_domain() {
        assert_eq!(resolve("example.com"), "https://example.com");
        assert_eq!(resolve("example.com/path"), "https://example.com/path");
    }

    #[test]
    fn keeps_ports() {
        assert_eq!(resolve("localhost:8080"), "https://localhost:8080");
        assert_eq!(resolve("127.0.0.1:3000/app"), "https://127.0.0.1:3000/app");
        assert_eq!(resolve("[::1]:3000"), "https://[::1]:3000");
    }

    #[test]
    fn plain_text_searches() {
        assert_eq!(resolve("rust"), "https://lite.duckduckgo.com/lite/?q=rust");
        assert_eq!(
            resolve("rust lang"),
            "https://lite.duckduckgo.com/lite/?q=rust%20lang"
        );
    }

    #[test]
    fn single_label_host_searches() {
        assert_eq!(
            resolve("intranet"),
            "https://lite.duckduckgo.com/lite/?q=intranet"
        );
    }

    #[test]
    fn unknown_scheme_searches() {
        assert_eq!(
            resolve("ftp://example.com"),
            "https://lite.duckduckgo.com/lite/?q=ftp%3A%2F%2Fexample%2Ecom"
        );
    }

    #[test]
    fn short_tld_searches() {
        assert_eq!(
            resolve("example.c"),
            "https://lite.duckduckgo.com/lite/?q=example%2Ec"
        );
    }

    #[test]
    fn non_numeric_port_searches() {
        assert_eq!(
            resolve("example.com:80x"),
            "https://lite.duckduckgo.com/lite/?q=example%2Ecom%3A80x"
        );
    }

    #[test]
    fn data_and_view_source_pass_through() {
        assert_eq!(resolve("data:text/html,x"), "data:text/html,x");
        assert_eq!(
            resolve("view-source:https://example.com"),
            "view-source:https://example.com"
        );
    }

    #[test]
    fn bare_localhost_and_ip_become_hosts() {
        assert_eq!(resolve("localhost"), "https://localhost");
        assert_eq!(resolve("192.168.0.1"), "https://192.168.0.1");
    }

    #[test]
    fn query_is_escaped() {
        assert_eq!(
            resolve("a&b=c"),
            "https://lite.duckduckgo.com/lite/?q=a%26b%3Dc"
        );
    }
}
