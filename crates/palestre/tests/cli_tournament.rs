#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! `palestre tournament` (D-018), avec les agents du dépôt.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_palestre");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Compile ou assemble les quatre agents du dépôt dans un dossier temporaire.
fn agents(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "palestre-cli-tournament-{tag}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let build = |command: &str, source: &str, name: &str| {
        let ok = Command::new(BIN)
            .arg(command)
            .arg(format!("{ROOT}/agents/{source}"))
            .arg("-o")
            .arg(dir.join(format!("{name}.pbc")))
            .status()
            .unwrap()
            .success();
        assert!(ok, "{source}");
    };
    build("asm", "idler.asm", "idler");
    build("compile", "harvester.agon", "harvester");
    build("compile", "hoarder.agon", "hoarder");
    build("compile", "sweeper.agon", "sweeper");
    dir
}

fn tournament(dir: &Path, names: &[&str], options: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(BIN)
        .arg("tournament")
        .args(names.iter().map(|name| dir.join(format!("{name}.pbc"))))
        .args(options)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn tournament_prints_a_ranking_of_every_agent() {
    let dir = agents("ranking");
    let names = ["idler", "harvester", "hoarder", "sweeper"];
    let (code, stdout) = tournament(&dir, &names, &["--seeds", "3"]);
    assert_eq!(code, Some(0), "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    // 4 × 3 paires ordonnées, une carte, trois graines.
    assert_eq!(lines[0], "4 agents, 1 carte(s), 3 graine(s) : 36 matches");
    assert!(lines[1].starts_with("rang  agent"), "{stdout}");
    assert_eq!(lines.len(), 2 + names.len(), "{stdout}");
    // Chaque agent a sa ligne, et chacun a joué 2 × 3 adversaires × 3 graines = 18 matches.
    for name in names {
        let row = lines[2..]
            .iter()
            .find(|line| line.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("{name} manque : {stdout}"));
        assert_eq!(row.split_whitespace().nth(2), Some("18"), "{row}");
    }
    // Celui qui ne fait rien finit dernier, sans une victoire.
    let last: Vec<&str> = lines[5].split_whitespace().collect();
    assert_eq!((last[1], last[3]), ("idler", "0"), "{stdout}");
    // Le même tournoi, relancé, affiche le même tableau.
    assert_eq!(tournament(&dir, &names, &["--seeds", "3"]).1, stdout);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tournament_details_name_each_match_with_its_map_and_seed() {
    let dir = agents("details");
    let (code, stdout) = tournament(
        &dir,
        &["harvester", "idler"],
        &["--details", "--seeds", "2"],
    );
    assert_eq!(code, Some(0), "{stdout}");
    let matches: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("carte "))
        .collect();
    assert_eq!(matches.len(), 4, "{stdout}");
    assert!(matches[0].starts_with("carte default, graine 0 : harvester (A) contre idler (B), "));
    assert!(matches[1].starts_with("carte default, graine 0 : idler (A) contre harvester (B), "));
    assert!(matches[3].starts_with("carte default, graine 1 : idler (A) contre harvester (B), "));
    assert!(
        matches.iter().all(|line| line.contains("harvester gagne")),
        "{stdout}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tournament_refuses_one_agent_two_agents_of_the_same_name_and_no_seed() {
    let dir = agents("refusals");
    assert_eq!(tournament(&dir, &["idler"], &[]).0, Some(2));
    assert_eq!(tournament(&dir, &["idler", "idler"], &[]).0, Some(1));
    assert_eq!(
        tournament(&dir, &["idler", "sweeper"], &["--seeds", "0"]).0,
        Some(2)
    );
    assert_eq!(tournament(&dir, &["idler", "missing"], &[]).0, Some(1));
    std::fs::remove_dir_all(&dir).unwrap();
}
