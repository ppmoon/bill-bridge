use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use crate::error::RuntimeError;

/// Validate an outbound vision-provider URL before any TCP connection is opened.
pub fn validate_egress_url(raw: &str) -> Result<Url, RuntimeError> {
    let url = Url::parse(raw).map_err(|_| RuntimeError::EgressTargetForbidden)?;
    if url.username() != "" || url.password().is_some() {
        return Err(RuntimeError::EgressTargetForbidden);
    }
    let scheme = url.scheme();
    let host = url.host().ok_or(RuntimeError::EgressTargetForbidden)?;
    let loopback = is_loopback_host(&host);

    match scheme {
        "https" => {}
        "http" if loopback => {}
        _ => return Err(RuntimeError::EgressTargetForbidden),
    }

    match host {
        Host::Domain(domain) => {
            if domain.eq_ignore_ascii_case("localhost") {
                return Ok(url);
            }
            // Hostname targets are resolved later; block obvious metadata names.
            if domain.eq_ignore_ascii_case("metadata.google.internal") {
                return Err(RuntimeError::EgressTargetForbidden);
            }
        }
        Host::Ipv4(ip) => check_ip(IpAddr::V4(ip), loopback)?,
        Host::Ipv6(ip) => check_ip(IpAddr::V6(ip), loopback)?,
    }
    Ok(url)
}

pub fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback() || mapped_ipv4(ip).is_some_and(|v4| v4.is_loopback()),
    }
}

pub fn check_ip(ip: IpAddr, allow_loopback: bool) -> Result<(), RuntimeError> {
    if is_blocked_ip(ip, allow_loopback) {
        Err(RuntimeError::EgressTargetForbidden)
    } else {
        Ok(())
    }
}

pub fn is_blocked_ip(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4, allow_loopback),
        IpAddr::V6(v6) => {
            if let Some(v4) = mapped_ipv4(&v6) {
                return is_blocked_v4(v4, allow_loopback);
            }
            if v6.is_loopback() {
                return !allow_loopback;
            }
            v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
        }
    }
}

fn is_blocked_v4(ip: Ipv4Addr, allow_loopback: bool) -> bool {
    if ip.is_loopback() {
        return !allow_loopback;
    }
    ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.octets()[0] == 0
        || is_cgnat(ip)
}

fn is_cgnat(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 100 && (octets[1] & 0b1100_0000) == 0b0100_0000
}

fn mapped_ipv4(ip: &Ipv6Addr) -> Option<Ipv4Addr> {
    ip.to_ipv4_mapped()
}

/// Resolve a hostname and reject any private / link-local / metadata address.
pub async fn assert_resolved_safe(url: &Url) -> Result<(), RuntimeError> {
    let host = url.host_str().ok_or(RuntimeError::EgressTargetForbidden)?;
    if host.eq_ignore_ascii_case("localhost") {
        return Ok(());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        let loopback = match ip {
            IpAddr::V4(v4) => v4.is_loopback(),
            IpAddr::V6(v6) => {
                v6.is_loopback() || mapped_ipv4(&v6).is_some_and(|v4| v4.is_loopback())
            }
        };
        return check_ip(ip, loopback);
    }

    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| RuntimeError::EgressTargetForbidden)?;
    let mut saw_any = false;
    for addr in addrs {
        saw_any = true;
        // Resolved public hosts must not land on private / metadata ranges.
        check_ip(addr.ip(), false)?;
    }
    if saw_any {
        Ok(())
    } else {
        Err(RuntimeError::EgressTargetForbidden)
    }
}

pub fn endpoint_from_provider(target_provider: &str) -> Result<String, RuntimeError> {
    if let Some(rest) = target_provider.strip_prefix("ollama:") {
        return Ok(rest.to_string());
    }
    if let Some(rest) = target_provider.strip_prefix("byok:") {
        // BYOK provider ids are resolved by the caller to a concrete HTTPS URL.
        if rest.starts_with("https://") || rest.starts_with("http://") {
            return Ok(rest.to_string());
        }
        return Err(RuntimeError::EgressTargetForbidden);
    }
    if target_provider.starts_with("https://") || target_provider.starts_with("http://") {
        return Ok(target_provider.to_string());
    }
    Err(RuntimeError::EgressTargetForbidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_https_public_and_local_ollama_http() {
        assert!(validate_egress_url("https://api.openai.com/v1/chat").is_ok());
        assert!(validate_egress_url("http://127.0.0.1:11434/api/generate").is_ok());
        assert!(validate_egress_url("http://localhost:11434").is_ok());
    }

    #[test]
    fn blocks_ssrf_targets() {
        let blocked = [
            "http://169.254.169.254/latest/meta-data/",
            "https://169.254.169.254/latest/meta-data/",
            "http://[::ffff:169.254.169.254]/latest/meta-data/",
            "file:///etc/passwd",
            "http://10.0.0.1/secret",
            "https://192.168.1.10/v1",
            "http://example.com/v1",
            "https://metadata.google.internal/",
            "ftp://127.0.0.1/file",
        ];
        for url in blocked {
            assert_eq!(
                validate_egress_url(url),
                Err(RuntimeError::EgressTargetForbidden),
                "{url}"
            );
        }
    }
}
