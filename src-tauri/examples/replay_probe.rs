//! The instant replay's test (`replay::adapters::probe`) with terms of one's own, from cargo:
//! the same report the settings window's page for developers gives, the clips kept.
//!
//! `cargo run --release --example replay_probe -- [seconds] [length] [sound] [fps] [folder]`:
//! `seconds` (600), the ring's `length` (120), `sound` (`system`, `off`, `mic`, `both`;
//! `system`), `fps` (30 or 60; 30), `folder` (the temp folder's `replay_probe`).

use great_island_lib::{
    capture::{sound::Sound, video::Rate},
    replay::adapters::probe::{self, Test},
};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize, default: u64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let test = Test {
        seconds: number(1, 600),
        length: number(2, 120) as u32,
        sound: match args.get(3).map_or("system", String::as_str) {
            "off" => Sound::Off,
            "mic" => Sound::Microphone,
            "both" => Sound::Both,
            _ => Sound::System,
        },
        rate: if number(4, 30) == 60 { Rate::Sixty } else { Rate::Thirty },
        folder: args
            .get(5)
            .map_or_else(|| std::env::temp_dir().join("replay_probe"), PathBuf::from),
        keep_clips: true,
    };
    match probe::run(test) {
        Ok(path) => println!("report: {}", path.display()),
        Err(e) => eprintln!("the report could not be written: {e}"),
    }
}
