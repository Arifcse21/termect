use std::net::{SocketAddr, UdpSocket};

use crate::util;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Ping,
    Traceroute,
    Dns,
    Whois,
    PortCheck,
    Curl,
    WakeOnLan,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Ping,
        Tool::Traceroute,
        Tool::Dns,
        Tool::Whois,
        Tool::PortCheck,
        Tool::Curl,
        Tool::WakeOnLan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Ping => "Ping",
            Tool::Traceroute => "Traceroute",
            Tool::Dns => "DNS lookup",
            Tool::Whois => "Whois",
            Tool::PortCheck => "TCP port check",
            Tool::Curl => "HTTP fetch (curl)",
            Tool::WakeOnLan => "Wake-on-LAN",
        }
    }

    pub fn action_id(self) -> &'static str {
        match self {
            Tool::Ping => "tool-ping",
            Tool::Traceroute => "tool-traceroute",
            Tool::Dns => "tool-dns",
            Tool::Whois => "tool-whois",
            Tool::PortCheck => "tool-port-check",
            Tool::Curl => "tool-curl",
            Tool::WakeOnLan => "tool-wol",
        }
    }

    pub fn from_action_id(id: &str) -> Option<Tool> {
        Tool::ALL.iter().copied().find(|t| t.action_id() == id)
    }

    pub fn description(self) -> &'static str {
        match self {
            Tool::Ping => "Send ICMP echo requests to a host (runs until Ctrl+C)",
            Tool::Traceroute => "Trace the network path to a host",
            Tool::Dns => "Query DNS records for a name (dig/nslookup/host)",
            Tool::Whois => "Look up domain or IP registration data",
            Tool::PortCheck => "Check whether a remote TCP port accepts connections",
            Tool::Curl => "Fetch a URL with progress and headers",
            Tool::WakeOnLan => "Send a Wake-on-LAN magic packet",
        }
    }

    /// (label, default value)
    pub fn fields(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Tool::Ping => vec![("Host", "")],
            Tool::Traceroute => vec![("Host", "")],
            Tool::Dns => vec![("Name", ""), ("Type (A/AAAA/MX/TXT/ANY)", "A")],
            Tool::Whois => vec![("Domain or IP", "")],
            Tool::PortCheck => vec![("Host", ""), ("Port", "22")],
            Tool::Curl => vec![("URL", "https://")],
            Tool::WakeOnLan => vec![
                ("MAC address", ""),
                ("Broadcast address", "255.255.255.255"),
            ],
        }
    }

    /// Build the argv (and a tab title) from the form values.
    pub fn build(self, values: &[String]) -> Result<(String, Vec<String>), String> {
        let v = |i: usize| values.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
        let host = v(0);
        let safe_host = |h: &str| -> Result<String, String> {
            if h.is_empty() {
                return Err("Host is required".into());
            }
            if !h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:_[]%".contains(c)) {
                return Err("Host contains invalid characters".into());
            }
            Ok(h.to_string())
        };
        match self {
            Tool::Ping => {
                let h = safe_host(&host)?;
                let exe = util::which("ping").ok_or("`ping` is not installed (iputils)")?;
                Ok((format!("ping {h}"), vec![exe.display().to_string(), h]))
            }
            Tool::Traceroute => {
                let h = safe_host(&host)?;
                let (exe, args) = if let Some(p) = util::which("traceroute") {
                    (p, vec![h.clone()])
                } else if let Some(p) = util::which("tracepath") {
                    (p, vec![h.clone()])
                } else {
                    return Err("neither `traceroute` nor `tracepath` is installed".into());
                };
                Ok((format!("traceroute {h}"), {
                    let mut a = vec![exe.display().to_string()];
                    a.extend(args);
                    a
                }))
            }
            Tool::Dns => {
                let name = safe_host(&host)?;
                let rtype = {
                    let t = v(1).to_ascii_uppercase();
                    if t.is_empty() {
                        "A".to_string()
                    } else if t.chars().all(|c| c.is_ascii_alphanumeric()) {
                        t
                    } else {
                        return Err("Record type contains invalid characters".into());
                    }
                };
                if let Some(p) = util::which("dig") {
                    Ok((
                        format!("dig {name} {rtype}"),
                        vec![
                            p.display().to_string(),
                            "+color=never".into(),
                            name,
                            rtype,
                        ],
                    ))
                } else if let Some(p) = util::which("nslookup") {
                    Ok((
                        format!("nslookup {name}"),
                        vec![p.display().to_string(), name],
                    ))
                } else if let Some(p) = util::which("host") {
                    Ok((
                        format!("host {name}"),
                        vec![p.display().to_string(), name],
                    ))
                } else {
                    Err("no DNS tool found (install bind-utils / dnsutils)".into())
                }
            }
            Tool::Whois => {
                let d = safe_host(&host)?;
                let exe = util::which("whois").ok_or("`whois` is not installed")?;
                Ok((format!("whois {d}"), vec![exe.display().to_string(), d]))
            }
            Tool::PortCheck => {
                let h = safe_host(&host)?;
                let port_s = v(1);
                let port: u16 = port_s
                    .parse()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or("Port must be 1-65535")?;
                if let Some(nc) = util::which("nc") {
                    Ok((
                        format!("port {h}:{port}"),
                        vec![
                            nc.display().to_string(),
                            "-v".into(),
                            "-z".into(),
                            "-w".into(),
                            "3".into(),
                            h,
                            port.to_string(),
                        ],
                    ))
                } else if let Some(bash) = util::which("bash") {
                    let script = format!(
                        "if timeout 3 bash -c 'exec 3<>/dev/tcp/{h}/{port}' 2>/dev/null; then echo '{h}:{port} is OPEN'; else echo '{h}:{port} is CLOSED or filtered'; fi"
                    );
                    Ok((
                        format!("port {h}:{port}"),
                        vec![bash.display().to_string(), "-c".into(), script],
                    ))
                } else {
                    Err("no `nc` or `bash` available for port checks".into())
                }
            }
            Tool::Curl => {
                let url = host;
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return Err("URL must start with http:// or https://".into());
                }
                if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err("URL must not contain whitespace".into());
                }
                let exe = util::which("curl").ok_or("`curl` is not installed")?;
                Ok((
                    format!("curl {url}"),
                    vec![
                        exe.display().to_string(),
                        "-L".into(),
                        "--progress-bar".into(),
                        url,
                    ],
                ))
            }
            Tool::WakeOnLan => {
                let mac = v(0);
                let bcast = {
                    let b = v(1);
                    if b.is_empty() {
                        "255.255.255.255".to_string()
                    } else {
                        b
                    }
                };
                if !crate::tools::parse_mac(&mac).is_some() {
                    return Err("MAC must look like aa:bb:cc:dd:ee:ff".into());
                }
                if bcast.parse::<std::net::Ipv4Addr>().is_err() {
                    return Err("Broadcast must be an IPv4 address".into());
                }
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                Ok((
                    format!("wol {mac}"),
                    vec![exe.display().to_string(), "--wol".into(), mac, bcast],
                ))
            }
        }
    }
}

pub fn parse_mac(mac: &str) -> Option<[u8; 6]> {
    let cleaned: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if cleaned.len() != 12 {
        return None;
    }
    let mut out = [0u8; 6];
    for i in 0..6 {
        out[i] = u8::from_str_radix(&cleaned[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Send a Wake-on-LAN magic packet. Returns a human readable report.
pub fn send_wol(mac: &str, broadcast: &str) -> Result<String, String> {
    let m = parse_mac(mac).ok_or("invalid MAC address")?;
    let addr: std::net::Ipv4Addr = broadcast
        .parse()
        .map_err(|_| "invalid broadcast address".to_string())?;
    let mut packet = Vec::with_capacity(102);
    packet.extend_from_slice(&[0xFF; 6]);
    for _ in 0..16 {
        packet.extend_from_slice(&m);
    }
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("bind failed: {e}"))?;
    sock.set_broadcast(true).map_err(|e| format!("cannot enable broadcast: {e}"))?;
    let mut sent = Vec::new();
    for port in [9u16, 7u16] {
        let sa = SocketAddr::from((addr, port));
        match sock.send_to(&packet, sa) {
            Ok(n) => sent.push(format!("sent {n} bytes to {sa}")),
            Err(e) => sent.push(format!("failed to send to {sa}: {e}")),
        }
    }
    let info = format!(
        "Wake-on-LAN magic packet for {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n{}\n\nNote: the target must have WoL enabled in firmware and be on the same L2 network (or have port 9 forwarded).",
        m[0], m[1], m[2], m[3], m[4], m[5],
        sent.join("\n")
    );
    Ok(info)
}
