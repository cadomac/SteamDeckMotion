//! Configuration from environment variables.
//!
//! - `SDMOTION_HTTP_PORT`: HTTP/WebSocket port (default: 27760)
//! - `SDMOTION_UDP_PORT`: UDP broadcast port (default: same as HTTP, 0 = disabled)
//! - `SDMOTION_BIND`: Bind address (default: 127.0.0.1 for localhost-only)

use std::net::SocketAddr;

/// Valid port range (1-65535)
const MIN_PORT: u16 = 1;
const MAX_PORT: u16 = 65535;

/// Application configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// HTTP and WebSocket bind address
    pub bind_addr: SocketAddr,
    /// UDP port (0 = disabled)
    pub udp_port: u16,
}

impl Config {
    /// Load configuration from environment variables.
    /// Uses safe defaults: 127.0.0.1:27760 for HTTP/WS, UDP enabled on same port.
    pub fn from_env() -> Result<Self, String> {
        let http_port = parse_port_env("SDMOTION_HTTP_PORT", 27760)?;
        let udp_port = parse_port_env("SDMOTION_UDP_PORT", http_port)?;
        let bind_host = std::env::var("SDMOTION_BIND").unwrap_or_else(|_| "127.0.0.1".into());

        let bind_addr: SocketAddr = format!("{}:{}", bind_host, http_port)
            .parse()
            .map_err(|e| format!("Invalid SDMOTION_BIND/SDMOTION_HTTP_PORT: {}", e))?;

        Ok(Self {
            bind_addr,
            udp_port,
        })
    }

    /// HTTP port number
    pub fn http_port(&self) -> u16 {
        self.bind_addr.port()
    }

    /// Whether UDP broadcast is enabled
    pub fn udp_enabled(&self) -> bool {
        self.udp_port != 0
    }
}

pub(crate) fn parse_port_env(name: &str, default: u16) -> Result<u16, String> {
    let s = match std::env::var(name) {
        Ok(v) => v,
        Err(_) => return Ok(default),
    };
    let port: u16 = s
        .parse()
        .map_err(|_| format!("{} must be a number 0-65535, got: {:?}", name, s))?;
    if port != 0 && (port < MIN_PORT || port > MAX_PORT) {
        return Err(format!(
            "{} must be 0 (disabled) or between {} and {}, got: {}",
            name, MIN_PORT, MAX_PORT, port
        ));
    }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_port_default() {
        let port = parse_port_env("SDMOTION_UNLIKELY_VAR_12345", 27760).unwrap();
        assert_eq!(port, 27760);
    }

    #[test]
    fn test_parse_port_zero_disabled() {
        // 0 is allowed for UDP disabled
        let key = "SDMOTION_TEST_PORT_ZERO_UNLIKELY_123";
        std::env::set_var(key, "0");
        let port = parse_port_env(key, 27760).unwrap();
        std::env::remove_var(key);
        assert_eq!(port, 0);
    }
}
