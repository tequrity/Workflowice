//! The "Flow" tab: channels with AI agents in an embedded terminal, plus the projects folder.
//!
//! Desktop only. The phone has no terminal and no agents, and its library must not carry commands that download and run
//! installers: for a virus scanner that is what a malware loader looks like. Only `detail` is shared.

#[cfg(desktop)]
pub mod agents;
#[cfg(desktop)]
pub mod attention;
#[cfg(desktop)]
pub mod caller;
#[cfg(desktop)]
pub mod claude_sync;
#[cfg(desktop)]
pub mod conpty;
pub mod detail;
#[cfg(desktop)]
pub mod drops;
#[cfg(desktop)]
pub mod events;
#[cfg(desktop)]
pub mod feed;
#[cfg(desktop)]
pub mod git;
#[cfg(desktop)]
pub mod logs;
#[cfg(desktop)]
pub mod message;
#[cfg(desktop)]
pub mod projects;
#[cfg(desktop)]
pub mod pty;
#[cfg(desktop)]
pub mod restore;
#[cfg(desktop)]
pub mod run;
#[cfg(desktop)]
pub mod screen;
#[cfg(desktop)]
pub mod search;
#[cfg(desktop)]
pub mod sessions;
#[cfg(desktop)]
pub mod shells;
#[cfg(desktop)]
pub mod spec;
#[cfg(desktop)]
pub mod tmux;
#[cfg(desktop)]
pub mod transcripts;
#[cfg(desktop)]
pub mod tree;
#[cfg(desktop)]
pub mod usage;
#[cfg(desktop)]
pub mod windows;
#[cfg(desktop)]
pub mod worklog;
