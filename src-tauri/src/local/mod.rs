//! The own agent: a model the user runs on this computer (llama.cpp) or on a server of theirs, working in a Flow
//! project through tools the app carries out itself. Desktop only, like the rest of Flow.

pub mod agent;
pub mod client;
pub mod peers;
pub mod project;
pub mod runtime;
pub mod server;
pub mod tools;
