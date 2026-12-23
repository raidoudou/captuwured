//! The remote control: programs of the user (the Captuwured Edge of a
//! Xeneon, a Stream Deck plugin) ask for clips and screenshots, and follow
//! what the app does, over the pipe `\\.\pipe\captuwured`.

pub mod pipe;
pub mod protocol;
pub mod server;
