//! Firewall hint (the app never changes the system by itself). Without root, detect whether ufw
//! or firewalld is running and give the user ready commands: allow the node port only from private networks and
//! tunnels — and undo exactly that.

use serde::Serialize;

/// Networks the node accepts connections from (same as the node filter, IPv4 only — the node listens on IPv4).
pub const NETS: [&str; 4] = [
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "100.64.0.0/10",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hint {
    /// `ufw` | `firewalld` | `windows` | `none` (no firewall running — nothing to do) | `unknown`.
    pub kind: String,
    /// Allow commands (run by the user, with sudo / as administrator); `None` — not needed.
    pub allow: Option<String>,
    /// Commands that undo exactly this rule.
    pub undo: Option<String>,
}

const RULE: &str = "Workflowice sync";

pub fn ufw(port: u16) -> Hint {
    let line = |verb: &str| {
        NETS.iter()
            .map(|n| {
                format!(
                    "sudo ufw {verb}allow from {n} to any port {port} proto tcp comment '{RULE}'"
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Hint {
        kind: "ufw".into(),
        allow: Some(line("")),
        undo: Some(line("delete ")),
    }
}

pub fn firewalld(port: u16) -> Hint {
    let line = |verb: &str| {
        let mut v: Vec<String> = NETS
            .iter()
            .map(|n| {
                format!(
                    "sudo firewall-cmd --permanent --{verb}-rich-rule='rule family=\"ipv4\" source address=\"{n}\" port port=\"{port}\" protocol=\"tcp\" accept'"
                )
            })
            .collect();
        v.push("sudo firewall-cmd --reload".into());
        v.join("\n")
    };
    Hint {
        kind: "firewalld".into(),
        allow: Some(line("add")),
        undo: Some(line("remove")),
    }
}

pub fn windows(port: u16) -> Hint {
    Hint {
        kind: "windows".into(),
        allow: Some(format!(
            "netsh advfirewall firewall add rule name=\"{RULE} {port}\" dir=in action=allow protocol=TCP localport={port} remoteip={}",
            NETS.join(",")
        )),
        undo: Some(format!(
            "netsh advfirewall firewall delete rule name=\"{RULE} {port}\""
        )),
    }
}

/// Whether a service is active (without root): `systemctl is-active <service>` → "active".
#[cfg(target_os = "linux")]
fn active(unit: &str) -> Option<bool> {
    let out = std::process::Command::new("systemctl")
        .args(["is-active", unit])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim() == "active")
}

/// Hint for this PC and node port.
pub fn detect(port: u16) -> Hint {
    #[cfg(target_os = "linux")]
    {
        match (active("ufw.service"), active("firewalld.service")) {
            (Some(true), _) => ufw(port),
            (_, Some(true)) => firewalld(port),
            (Some(false), Some(false)) => Hint {
                kind: "none".into(),
                allow: None,
                undo: None,
            },
            _ => Hint {
                kind: "unknown".into(),
                allow: None,
                undo: None,
            },
        }
    }
    #[cfg(windows)]
    {
        windows(port)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = port;
        Hint {
            kind: "unknown".into(),
            allow: None,
            undo: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_allow_only_private_networks_and_undo_exactly_that() {
        let h = ufw(41000);
        let (allow, undo) = (h.allow.unwrap(), h.undo.unwrap());
        assert_eq!(allow.lines().count(), 4);
        assert!(allow.contains("from 192.168.0.0/16 to any port 41000 proto tcp"));
        assert!(!allow.contains("0.0.0.0/0") && !allow.contains("from any"));
        for (a, u) in allow.lines().zip(undo.lines()) {
            assert_eq!(u, a.replace("ufw allow", "ufw delete allow"));
        }
        let f = firewalld(41000);
        assert!(
            f.allow.unwrap().contains("--add-rich-rule")
                && f.undo.unwrap().contains("--remove-rich-rule")
        );
        let w = windows(41000);
        assert!(
            w.allow
                .unwrap()
                .contains("remoteip=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10")
        );
        assert!(w.undo.unwrap().contains("delete rule"));
    }
}
