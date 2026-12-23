//! Potřebuje nainstalované libmpv a ffmpeg (Linux, CI knihovnu dodá).
#![cfg(not(windows))]

use std::process::Command;
use std::time::{Duration, Instant};

use lumen_player::{Event, Media, Player, TrackKind, is_hdr};
use serde_json::json;

fn sample(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("lumen-{}-{name}.mkv", std::process::id()));
    let done = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=d=3:s=160x90:r=10",
            "-f",
            "lavfi",
            "-i",
            "sine=d=3",
        ])
        .args([
            "-metadata:s:a:0",
            "language=cze",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ])
        .arg(&path)
        .status()
        .expect("ffmpeg");
    assert!(done.success());
    path.to_string_lossy().into_owned()
}

fn wait(player: &Player, until: impl Fn(&[Event]) -> bool) -> Vec<Event> {
    let started = Instant::now();
    let mut seen = Vec::new();
    while !until(&seen) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "mpv neodpovědělo: {seen:?}"
        );
        seen.extend(player.poll());
        std::thread::sleep(Duration::from_millis(5));
    }
    seen
}

#[test]
fn plays_a_file_from_a_position_to_the_end() {
    let player = Player::new(None).unwrap();
    player
        .load(&Media {
            url: sample("play"),
            start: 2.0,
            ..Default::default()
        })
        .unwrap();
    let events = wait(&player, |seen| seen.contains(&Event::Ended));
    assert!(events.contains(&Event::Loaded));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Duration(d) if (2.9..3.2).contains(d)))
    );
    let first = events.iter().find_map(|event| match event {
        Event::Position(position) if *position > 0.0 => Some(*position),
        _ => None,
    });
    assert!(
        first.unwrap() >= 1.9,
        "nezačalo od uložené pozice: {first:?}"
    );
    let audio = events.iter().find_map(|event| match event {
        Event::Tracks(tracks) => tracks
            .iter()
            .find(|track| track.kind == TrackKind::Audio)
            .cloned(),
        _ => None,
    });
    assert_eq!(audio.unwrap().lang, "cze");
}

#[test]
fn reports_a_missing_file() {
    let player = Player::new(None).unwrap();
    player
        .load(&Media {
            url: "/neexistuje.mkv".into(),
            ..Default::default()
        })
        .unwrap();
    wait(&player, |seen| {
        seen.iter().any(|event| matches!(event, Event::Failed(_)))
    });
}

#[test]
fn recognises_hdr() {
    assert!(is_hdr(&json!({ "gamma": "pq" })));
    assert!(is_hdr(&json!({ "gamma": "hlg" })));
    assert!(is_hdr(&json!({ "colormatrix": "dolbyvision" })));
    assert!(is_hdr(&json!({ "sig-peak": 4.9 })));
    assert!(!is_hdr(&json!({ "gamma": "bt.1886", "sig-peak": 1.0 })));
}
