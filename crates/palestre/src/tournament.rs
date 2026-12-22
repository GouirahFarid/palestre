//! `palestre tournament` : charge les agents et les cartes, appelle `arena::tournament`, et affiche le classement
//! (D-018). Aucune règle ici : qui joue contre qui et comment on classe est dans la crate `arena`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use arena::{Config, Map, Played, Tournament};
use pbc::Program;

use crate::{DEFAULT_MAP, fail, load};

/// Le nom sous lequel un fichier apparaît dans le tableau : son nom sans dossier ni extension.
fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn tournament(
    agents: &[PathBuf],
    maps: &[PathBuf],
    seeds: u64,
    config: &Config,
    details: bool,
) -> ExitCode {
    let names: Vec<String> = agents.iter().map(|path| name(path)).collect();
    for (index, agent) in names.iter().enumerate() {
        if names.iter().take(index).any(|earlier| earlier == agent) {
            eprintln!(
                "palestre tournament : deux agents s'appellent « {agent} » ; renommez l'un des fichiers"
            );
            return ExitCode::FAILURE;
        }
    }
    let mut programs = Vec::new();
    for path in agents {
        match load("tournament", path) {
            Ok(program) => programs.push(program),
            Err(code) => return code,
        }
    }
    let (map_names, maps) = match load_maps(maps) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let seeds: Vec<u64> = (0..seeds).collect();

    let programs: Vec<&Program> = programs.iter().collect();
    let result = arena::tournament(&programs, &maps, &seeds, config);

    println!(
        "{} agents, {} carte(s), {} graine(s) : {} matches",
        names.len(),
        maps.len(),
        seeds.len(),
        result.matches.len()
    );
    if details {
        for played in &result.matches {
            println!("{}", describe(played, &names, &map_names));
        }
    }
    print_standings(&result, &names);
    ExitCode::SUCCESS
}

/// Les cartes données, ou la carte par défaut s'il n'y en a aucune, avec le nom de chacune.
fn load_maps(paths: &[PathBuf]) -> Result<(Vec<String>, Vec<Map>), ExitCode> {
    if paths.is_empty() {
        let map = Map::parse(DEFAULT_MAP)
            .map_err(|error| fail("tournament", Path::new("carte par défaut"), error))?;
        return Ok((vec!["default".to_string()], vec![map]));
    }
    let mut names = Vec::new();
    let mut maps = Vec::new();
    for path in paths {
        let text = fs::read_to_string(path).map_err(|error| fail("tournament", path, error))?;
        maps.push(Map::parse(&text).map_err(|error| fail("tournament", path, error))?);
        names.push(name(path));
    }
    Ok((names, maps))
}

/// Une ligne par match, avec de quoi le rejouer seul : `palestre match <A> <B> --map … --seed …`.
fn describe(played: &Played, names: &[String], maps: &[String]) -> String {
    let of =
        |list: &[String], index: usize| list.get(index).cloned().unwrap_or_else(|| "?".to_string());
    let [a, b] = played.sides.map(|entrant| of(names, entrant));
    let [(carried_a, _), (carried_b, _)] = played.scores;
    let outcome = match played.winner {
        Some(0) => format!("{a} gagne"),
        Some(_) => format!("{b} gagne"),
        None => "match nul".to_string(),
    };
    format!(
        "carte {}, graine {} : {a} (A) contre {b} (B), {} tours : {outcome}, porté {carried_a} à {carried_b}",
        of(maps, played.map),
        played.seed,
        played.turns
    )
}

fn print_standings(result: &Tournament, names: &[String]) {
    let width = names
        .iter()
        .map(|name| name.chars().count())
        .max()
        .unwrap_or(0)
        .max("agent".len());
    println!(
        "{:>4}  {:<width$}  {:>5}  {:>6}  {:>4}  {:>6}  {:>6}  {:>6}  {:>7}",
        "rang", "agent", "joués", "gagnés", "nuls", "perdus", "points", "porté", "énergie"
    );
    for standing in &result.standings {
        let name = names.get(standing.entrant).map_or("?", String::as_str);
        println!(
            "{:>4}  {:<width$}  {:>5}  {:>6}  {:>4}  {:>6}  {:>6}  {:>6}  {:>7}",
            result.rank(standing),
            name,
            standing.played,
            standing.won,
            standing.drawn,
            standing.lost,
            standing.points(),
            standing.carried,
            standing.energy
        );
    }
}
