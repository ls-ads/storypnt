//! A model's address, read for what storypnt says and decides about it:
//! the host a call goes to, whether that is this machine, and what the
//! address may show. A name and password written into an address
//! (`http://name:password@host`) are never shown or kept. (SAFE-006)
//!
//! Only read here, never reached: the connection is `http`'s.

/// The host of `url` with its port, as a person would name the place:
/// `api.anthropic.com`, `127.0.0.1:11434`, `[::1]:8080`. Any name and
/// password before an `@` are left out.
pub fn host(url: &str) -> &str {
    let authority = authority(url);
    authority.rsplit_once('@').map_or(authority, |(_, host)| host)
}

/// The host alone, without its port or brackets: `127.0.0.1`, `::1`.
pub fn hostname(url: &str) -> &str {
    let host = host(url);
    match host.strip_prefix('[') {
        Some(inner) => inner.split(']').next().unwrap_or(inner),
        None => host.split(':').next().unwrap_or(host),
    }
}

/// The port the address names, if it names one.
pub fn port(url: &str) -> Option<u16> {
    let host = host(url);
    let after = match host.strip_prefix('[') {
        Some(inner) => inner.split_once(']').map_or("", |(_, after)| after),
        None => host,
    };
    after.rsplit_once(':').and_then(|(_, port)| port.parse().ok())
}

/// Whether the address is this machine: `localhost`, a name under
/// `.localhost`, or a loopback address (`127.x.x.x`, `::1`). Nothing sent
/// there leaves the machine, and no proxy is asked to carry it.
pub fn is_local(url: &str) -> bool {
    let name = hostname(url).to_ascii_lowercase();
    let loopback_v4 = {
        let parts: Vec<&str> = name.split('.').collect();
        parts.len() == 4
            && parts[0] == "127"
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.len() <= 3 && part.chars().all(|c| c.is_ascii_digit()))
    };
    name == "localhost" || name.ends_with(".localhost") || loopback_v4 || name == "::1" || name == "0:0:0:0:0:0:0:1"
}

/// Whether the address carries a password: `http://name:password@host`.
pub fn has_password(url: &str) -> bool {
    authority(url)
        .rsplit_once('@')
        .is_some_and(|(user, _)| user.contains(':'))
}

/// The address as storypnt may show it: any name and password left out.
pub fn shown(url: &str) -> String {
    let authority = authority(url);
    match authority.rsplit_once('@') {
        Some((user, _)) => url.replacen(&format!("{user}@"), "", 1),
        None => url.to_string(),
    }
}

/// What follows the scheme, up to the path: `name:password@host:port`.
fn authority(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_for_its_host_and_port() {
        assert_eq!(host("https://api.anthropic.com/v1"), "api.anthropic.com");
        assert_eq!(host("http://writer:secret@127.0.0.1:8080/v1"), "127.0.0.1:8080");
        assert_eq!(hostname("http://[::1]:8080/v1"), "::1");
        assert_eq!(port("http://[::1]:8080/v1"), Some(8080));
        assert_eq!(port("http://localhost:11434/v1"), Some(11434));
        assert_eq!(port("https://api.x.ai/v1"), None);
    }

    #[test]
    fn this_machine_is_known_however_it_is_written() {
        for here in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:8080",
            "http://127.1.2.3/v1",
            "http://[::1]:1234/v1",
            "http://user:pw@127.0.0.1:9/v1",
            "http://models.localhost/v1",
        ] {
            assert!(is_local(here), "{here}");
        }
        for away in [
            "https://api.openai.com/v1",
            "http://127.example.com/v1",
            "http://10.0.0.5:11434/v1",
        ] {
            assert!(!is_local(away), "{away}");
        }
    }

    #[test]
    fn a_password_in_an_address_is_found_and_never_shown() {
        let url = "http://writer:hunter2@127.0.0.1:8080/v1";
        assert!(has_password(url));
        assert_eq!(shown(url), "http://127.0.0.1:8080/v1");
        assert!(!has_password("http://writer@127.0.0.1/v1"));
        assert_eq!(shown("https://api.mistral.ai/v1"), "https://api.mistral.ai/v1");
    }
}
