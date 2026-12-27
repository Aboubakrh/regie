//! Adaptateurs concrets : SQLite, fichiers, ffmpeg, réseau local, chiffrement.
pub mod discovery;
pub mod ffmpeg;
pub mod inbox;
pub mod media_server;
pub mod microphone;
pub mod secure_channel;
pub mod sqlite;
pub mod sync_engine;
pub mod vault;
mod transfer_link;
pub mod model;
pub mod whisper;
mod subtitles;
pub mod android;
