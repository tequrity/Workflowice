//! Who asks the Flow core for something. The rules differ where the difference matters: who owns the size of a terminal,
//! whose look at a channel counts as "seen", and which files are open to them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The app's own window on this computer.
    Local,
    /// Another device of the person.
    Remote,
}
