//! Which tables are synced and how. Everything not listed here stays on the device:
//! settings, Flow channels and agent work in them, agent keys, service tables.

/// How a record is identified the same way on all devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Local `id INTEGER` + global `uid TEXT` (since migration 15).
    Uid,
    /// Text `id`, already global (note and attachment UUIDs).
    TextId,
    /// Natural key — the report day (`day`).
    Day,
}

/// What to do with two concurrent (independent) edits of the same record, besides "newer wins".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    /// Smaller of the non-empty: two different "stops" of the same time segment — the earlier (the timer was stopped
    /// then).
    MinNonNull,
    /// Larger: "the reminder already fired", "how many times reminded".
    Max,
}

/// Where to put the losing text version so a concurrent edit isn't lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    NoteVersion,
    ReportVersion,
}

#[derive(Debug, Clone, Copy)]
pub struct Ref {
    pub col: &'static str,
    pub target: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Poly {
    pub type_col: &'static str,
    pub id_col: &'static str,
    pub targets: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub table: &'static str,
    pub key: Key,
    /// References to local integer `id`s of other tables (sent as `uid`).
    pub refs: &'static [Ref],
    pub poly: Option<Poly>,
    /// SQL condition over row `{r}`: only such rows are synced.
    pub only: Option<&'static str>,
    pub merge: &'static [(&'static str, Merge)],
    pub keep: Option<Keep>,
    /// SQL expression over `NEW` — the same `uid` for a record each device creates itself (series events,
    /// event reminders), so they don't duplicate. NULL — random.
    pub uid_rule: Option<&'static str>,
}

const NONE: &[Ref] = &[];

/// Order matters: parents before children (that's how changes of one batch are applied).
pub const SPECS: &[Spec] = &[
    Spec {
        table: "event_series",
        key: Key::Uid,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "events",
        key: Key::Uid,
        refs: &[Ref {
            col: "series_id",
            target: "event_series",
        }],
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: Some(
            "CASE WHEN NEW.series_id IS NOT NULL THEN (SELECT s.uid FROM event_series s WHERE s.id = NEW.series_id) || '@' || NEW.day END",
        ),
    },
    Spec {
        table: "event_reminders",
        key: Key::Uid,
        refs: &[Ref {
            col: "event_id",
            target: "events",
        }],
        poly: None,
        only: None,
        merge: &[("fired", Merge::Max)],
        keep: None,
        uid_rule: Some(
            "(SELECT e.uid FROM events e WHERE e.id = NEW.event_id) || '#' || NEW.offset_min",
        ),
    },
    Spec {
        table: "event_comments",
        key: Key::Uid,
        refs: &[Ref {
            col: "event_id",
            target: "events",
        }],
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "messages",
        key: Key::Uid,
        refs: &[Ref {
            col: "event_id",
            target: "events",
        }],
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "notes",
        key: Key::TextId,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: Some(Keep::NoteVersion),
        uid_rule: None,
    },
    Spec {
        table: "note_versions",
        key: Key::Uid,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "attachments",
        key: Key::TextId,
        refs: &[Ref {
            col: "message_id",
            target: "messages",
        }],
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "tasks",
        key: Key::Uid,
        refs: &[
            Ref {
                col: "message_id",
                target: "messages",
            },
            Ref {
                col: "event_id",
                target: "events",
            },
        ],
        poly: None,
        // Agent work in a Flow channel stays on the device, like the channel itself.
        only: Some("{r}.channel_id IS NULL"),
        merge: &[("long_reminded", Merge::Max)],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "task_intervals",
        key: Key::Uid,
        refs: &[Ref {
            col: "task_id",
            target: "tasks",
        }],
        poly: None,
        only: Some(
            "NOT EXISTS (SELECT 1 FROM tasks t WHERE t.id = {r}.task_id AND t.channel_id IS NOT NULL)",
        ),
        merge: &[("end_at", Merge::MinNonNull)],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "process_steps",
        key: Key::Uid,
        refs: &[Ref {
            col: "parent_id",
            target: "process_steps",
        }],
        poly: Some(Poly {
            type_col: "ref_type",
            id_col: "ref_id",
            targets: &[
                ("task", "tasks"),
                ("event", "events"),
                ("message", "messages"),
            ],
        }),
        only: Some(
            "NOT ({r}.ref_type = 'task' AND EXISTS (SELECT 1 FROM tasks t WHERE t.id = {r}.ref_id AND t.channel_id IS NOT NULL))",
        ),
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    Spec {
        table: "reports",
        key: Key::Day,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: Some(Keep::ReportVersion),
        uid_rule: None,
    },
    Spec {
        table: "report_versions",
        key: Key::Uid,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
    // Only grows: `sync::step` asks `revocations::admit` before writing.
    Spec {
        table: crate::revocations::TABLE,
        key: Key::TextId,
        refs: NONE,
        poly: None,
        only: None,
        merge: &[],
        keep: None,
        uid_rule: None,
    },
];

pub fn spec(table: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.table == table)
}

impl Spec {
    /// Column holding the global key.
    pub fn uid_col(&self) -> &'static str {
        match self.key {
            Key::Uid => "uid",
            Key::TextId => "id",
            Key::Day => "day",
        }
    }

    /// Columns not sent as data (keys).
    pub fn is_key_col(&self, col: &str) -> bool {
        match self.key {
            Key::Uid => col == "id" || col == "uid",
            Key::TextId => col == "id",
            Key::Day => col == "day",
        }
    }

    pub fn ref_target(&self, col: &str) -> Option<&'static str> {
        self.refs.iter().find(|r| r.col == col).map(|r| r.target)
    }

    pub fn only_sql(&self, alias: &str) -> String {
        self.only
            .map(|o| o.replace("{r}", alias))
            .unwrap_or_else(|| "1".into())
    }

    pub fn order(&self) -> usize {
        SPECS
            .iter()
            .position(|s| s.table == self.table)
            .unwrap_or(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reference_points_to_an_earlier_or_same_synced_table() {
        for s in SPECS {
            for r in s.refs {
                let t = spec(r.target)
                    .unwrap_or_else(|| panic!("{}.{} → {}", s.table, r.col, r.target));
                assert!(
                    t.order() <= s.order(),
                    "{} must come after {}",
                    s.table,
                    t.table
                );
            }
            if let Some(p) = s.poly {
                for (_, t) in p.targets {
                    assert!(spec(t).unwrap().order() < s.order());
                }
            }
        }
    }

    #[test]
    fn local_only_tables_are_not_synced() {
        for t in [
            "settings",
            "flow_channels",
            "agent_keys",
            "notes_fts",
            "local_messages",
            "local_conversations",
            "local_channel_project",
            "local_peers",
        ] {
            assert!(spec(t).is_none(), "{t}");
        }
    }
}
