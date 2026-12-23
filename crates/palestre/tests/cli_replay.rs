#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! `palestre replay` (D-023), de bout en bout : d'un match joué à sa page de rejeu.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_palestre");

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("palestre-cli-replay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn palestre(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn replay_writes_the_page_of_a_played_match() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = temp("page");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["harvester", "idler"] {
        let source = format!("{root}/agents/{name}.asm");
        let out = palestre(&["asm", &source, "-o", &path(&format!("{name}.pbc"))]);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    let out = palestre(&[
        "match",
        &path("harvester.pbc"),
        &path("idler.pbc"),
        "--seed",
        "1",
        "--log",
        &path("match.json"),
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));

    let out = palestre(&[
        "replay",
        &path("match.json"),
        "-o",
        &path("rejeu.html"),
        "--step-ms",
        "150",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let page = std::fs::read_to_string(path("rejeu.html")).unwrap();
    let log =
        arena::MatchLog::from_json(&std::fs::read_to_string(path("match.json")).unwrap()).unwrap();
    assert!(text(&out.stdout).contains(&format!(
        "({} tours, {} octets)",
        log.turns.len(),
        page.len()
    )));
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.contains("Vainqueur : agent 0"));
    assert!(page.contains("<main style=\"--dt:150ms\">"));
    assert_eq!(
        page.matches("<section class=\"frame\"").count(),
        log.turns.len() + 2
    );

    // La page ne dépend que du journal : la réécrire donne les mêmes octets.
    let again = palestre(&[
        "replay",
        &path("match.json"),
        "-o",
        &path("encore.html"),
        "--step-ms",
        "150",
    ]);
    assert!(again.status.success());
    assert_eq!(std::fs::read_to_string(path("encore.html")).unwrap(), page);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn replay_refuses_what_is_not_a_match_log() {
    let dir = temp("refus");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let out = palestre(&["replay", &path("absent.json"), "-o", &path("a.html")]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("palestre replay"));

    std::fs::write(path("faux.json"), "{\"width\": 3}").unwrap();
    let out = palestre(&["replay", &path("faux.json"), "-o", &path("b.html")]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("JSON invalide"),
        "{}",
        text(&out.stderr)
    );
    assert!(!dir.join("b.html").exists());

    // Une faute inconnue : le journal est du JSON valide, mais pas un journal de match.
    let unknown = "{\"width\":1,\"height\":1,\"walls\":[],\"start\":{\"agents\":[],\"resources\":[]},\
                   \"turns\":[{\"turn\":1,\"agents\":[{\"id\":0,\"gas_used\":0,\"fault\":\"<script>\",\
                   \"act\":null,\"trace\":[]}],\"after\":{\"agents\":[],\"resources\":[]}}],\
                   \"final_state\":{\"agents\":[],\"resources\":[]},\"winner\":null}";
    std::fs::write(path("faute.json"), unknown).unwrap();
    let out = palestre(&["replay", &path("faute.json"), "-o", &path("c.html")]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("faute inconnue"),
        "{}",
        text(&out.stderr)
    );
    assert!(!dir.join("c.html").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
