//! Death's Door on the tablet.
//!
//! The app hosts a game itself or connects to a server elsewhere. Either way it
//! talks to the server over HTTP, so everything past [`session`] is the same.

pub mod link;
pub mod qr;
pub mod session;
pub mod settings;
pub mod ui;
