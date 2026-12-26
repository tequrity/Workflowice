//! Firewall hint (the app never changes the system by itself). Without root, detect whether ufw
//! or firewalld is running and give the user ready commands: allow a port only from private networks and tunnels — and
//! undo exactly that.

use serde::Serialize;

/// What a port is opened for.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    /// The rule's name where the firewall keeps one.
    name: &'static str,
    protos: &'static [&'static str],
    /// Protocols the same port may have been opened for on another occasion: undone too.
    also_undo: &'static [&'static str],
}

/// The sync node.
pub const SYNC: Rule = Rule {
    name: "Workflowice sync",
    protos: &["tcp"],
    also_undo: &[],
};
/// Access to Flow: connections are UDP.
pub const FLOW: Rule = Rule {
    name: "Workflowice Flow",
    protos: &["udp"],
    also_undo: &["tcp"],
};
/// While a computer joins by a code: it asks for the key over TCP on the same port.
pub const FLOW_CODE: Rule = Rule {
    name: "Workflowice Flow",
    protos: &["udp", "tcp"],
    also_undo: &[],
};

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

impl Rule {
    fn pairs(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.protos
            .iter()
            .flat_map(|p| NETS.iter().map(move |n| (*n, *p)))
    }

    /// What its undo commands are about.
    fn undone(self) -> Self {
        Self {
            protos: if self.also_undo.is_empty() {
                self.protos
            } else {
                &["udp", "tcp"]
            },
            ..self
        }
    }
}

/// Several commands as one: pasted line by line, the lines after the first would go to sudo's question about the
/// password in some terminals.
fn as_one(commands: &[String], between: &str) -> String {
    commands.join(&format!("{between} \\\n"))
}
/// Stop at the first failure.
const AND: &str = " &&";
/// Go on: a rule that is already gone doesn't keep the others.
const THEN: &str = ";";

pub fn ufw(port: u16, rule: Rule) -> Hint {
    let line = |rule: Rule, verb: &str, between: &str| {
        let v = rule
            .pairs()
            .map(|(n, p)| {
                format!(
                    "sudo ufw {verb}allow from {n} to any port {port} proto {p} comment '{}'",
                    rule.name
                )
            })
            .collect::<Vec<_>>();
        as_one(&v, between)
    };
    Hint {
        kind: "ufw".into(),
        allow: Some(line(rule, "", AND)),
        undo: Some(line(rule.undone(), "delete ", THEN)),
    }
}

pub fn firewalld(port: u16, rule: Rule) -> Hint {
    let line = |rule: Rule, verb: &str, between: &str| {
        let mut v: Vec<String> = rule
            .pairs()
            .map(|(n, p)| {
                format!(
                    "sudo firewall-cmd --permanent --{verb}-rich-rule='rule family=\"ipv4\" source address=\"{n}\" port port=\"{port}\" protocol=\"{p}\" accept'"
                )
            })
            .collect();
        v.push("sudo firewall-cmd --reload".into());
        as_one(&v, between)
    };
    Hint {
        kind: "firewalld".into(),
        allow: Some(line(rule, "add", AND)),
        undo: Some(line(rule.undone(), "remove", THEN)),
    }
}

pub fn windows(port: u16, rule: Rule) -> Hint {
    let name = format!("{} {port}", rule.name);
    let allow = |proto: &&str| {
        format!(
            "netsh advfirewall firewall add rule name=\"{name}\" dir=in action=allow protocol={} localport={port} remoteip={}",
            proto.to_uppercase(),
            NETS.join(",")
        )
    };
    Hint {
        kind: "windows".into(),
        allow: Some(rule.protos.iter().map(allow).collect::<Vec<_>>().join("\n")),
        // Removes every rule of this name.
        undo: Some(format!(
            "netsh advfirewall firewall delete rule name=\"{name}\""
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

/// The service also runs while ufw itself is switched off; its settings say which it is.
#[cfg(any(target_os = "linux", test))]
fn ufw_enabled(conf: &str) -> bool {
    !conf
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("ENABLED=no"))
}

/// Hint for this PC and port.
pub fn detect(port: u16, rule: Rule) -> Hint {
    #[cfg(target_os = "linux")]
    {
        let ufw_on = active("ufw.service").map(|on| {
            on && std::fs::read_to_string("/etc/ufw/ufw.conf").map_or(true, |c| ufw_enabled(&c))
        });
        match (ufw_on, active("firewalld.service")) {
            (Some(true), _) => ufw(port, rule),
            (_, Some(true)) => firewalld(port, rule),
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
        windows(port, rule)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (port, rule);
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
        let h = ufw(41000, SYNC);
        let (allow, undo) = (h.allow.unwrap(), h.undo.unwrap());
        assert_eq!(allow.lines().count(), 4);
        assert!(allow.contains("from 192.168.0.0/16 to any port 41000 proto tcp"));
        assert!(!allow.contains("0.0.0.0/0") && !allow.contains("from any"));
        for (a, u) in allow.lines().zip(undo.lines()) {
            let a = a.replace("ufw allow", "ufw delete allow");
            assert_eq!(u, a.replace("' && \\", "'; \\"));
        }
        // One command: every line but the last goes on.
        let goes_on = allow.lines().filter(|l| l.ends_with("&& \\")).count();
        assert_eq!(goes_on, 3);
        let f = firewalld(41000, SYNC);
        assert!(
            f.allow.unwrap().contains("--add-rich-rule")
                && f.undo.unwrap().contains("--remove-rich-rule")
        );
        let w = windows(41000, SYNC);
        assert!(
            w.allow
                .unwrap()
                .contains("remoteip=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10")
        );
        assert!(w.undo.unwrap().contains("delete rule"));
    }

    #[test]
    fn a_ufw_that_is_switched_off_blocks_nothing() {
        assert!(ufw_enabled("# x\nENABLED=yes\nLOGLEVEL=low\n") && ufw_enabled(""));
        assert!(!ufw_enabled("# x\nENABLED=no\n"));
    }

    #[test]
    fn tcp_is_opened_for_a_code_only_and_undone_always() {
        for of in [ufw, firewalld] {
            let (h, code) = (of(38940, FLOW), of(38940, FLOW_CODE));
            let allow = h.allow.unwrap();
            assert!(allow.contains("udp") && !allow.contains("tcp"));
            assert_eq!(h.undo, code.undo);
            assert!(h.undo.unwrap().contains("tcp"));
        }
        let w = windows(38940, FLOW).allow.unwrap();
        assert!(w.contains("protocol=UDP") && !w.contains("protocol=TCP"));
    }

    #[test]
    fn joining_by_a_code_opens_both_protocols_and_still_only_private_networks() {
        for h in [ufw(38940, FLOW_CODE), firewalld(38940, FLOW_CODE)] {
            let (allow, undo) = (h.allow.unwrap(), h.undo.unwrap());
            for net in NETS {
                for proto in ["udp", "tcp"] {
                    for all in [&allow, &undo] {
                        let hits = all.lines().filter(|l| l.contains(net) && l.contains(proto));
                        assert_eq!(hits.count(), 1, "{net} {proto}");
                    }
                }
            }
        }
        let w = windows(38940, FLOW_CODE).allow.unwrap();
        assert!(w.contains("protocol=UDP") && w.contains("protocol=TCP"));
        assert!(w.lines().all(|l| l.contains("remoteip=10.0.0.0/8,")));
    }
}
