//! What Flow can do, for any client: the app's window (`flow_commands`, `flow_sessions`) and other devices. Nothing here
//! knows about Tauri: events go to [`Flow::events`], and output to a viewer's own sink. Every function may block (disk,
//! tmux, a program that doesn't read its input), so callers run them off their async threads where it matters.

mod channels;

mod feed;
mod files;
mod launch;
mod service;
mod sessions;
mod terminal;
#[cfg(all(test, unix))]
pub(crate) mod tests;

pub use self::channels::ChannelView;
pub use self::feed::{FeedAsk, FeedView};
pub use self::files::Listing;
pub use self::launch::StartFrom;
pub use self::service::{Flow, Host};
pub use self::sessions::{Imported, SessionsView};
