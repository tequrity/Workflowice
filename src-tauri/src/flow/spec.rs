//! What to run in a channel's terminal, kept separate from the terminal itself (`pty`) so that the agent descriptions
//! (`agents`) and tmux can build the launch without depending on how it is executed.

/// What to run.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: std::path::PathBuf,
    pub env: Vec<(String, String)>,
    /// The program (a tmux client) switches to a screen of its own first, and what is typed before that is lost: input
    /// has to wait for it.
    pub own_screen: bool,
}
