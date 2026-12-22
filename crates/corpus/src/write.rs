//! Écrire un cas sur disque, au format de `corpus/FORMAT.md` : l'inverse de `load_case` (D-020).
//!
//! Un cas généré ou réduit par le fuzzer devient un dossier que tout groupe rejoue avec le `demo-exec.py` du sujet.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use exec::message::ResultMsg;
use pbc::SPEC_VERSION;
use serde_json::json;

use crate::case::{Answer, Call, Case, ExecCase, Expectation};

/// Écrit `root/<nom du cas>/` : `case.toml`, `program.pbc`, et `expected.json` si le cas s'exécute. Rend le dossier.
pub fn write_case(root: &Path, case: &Case) -> io::Result<PathBuf> {
    let dir = root.join(&case.name);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("case.toml"), case_toml(case))?;
    fs::write(dir.join("program.pbc"), &case.program)?;
    if let Expectation::Runs(execs) = &case.expectation {
        fs::write(dir.join("expected.json"), expected_json(execs))?;
    }
    Ok(dir)
}

/// Une chaîne TOML : seuls `\` et `"` demandent un échappement dans ce que nous écrivons.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn case_toml(case: &Case) -> String {
    let mut text = format!(
        "description = {}\ncategory = {}\nclause = {}\n",
        quote(&case.description),
        quote(&case.category),
        quote(&case.clause)
    );
    // `write!` dans une `String` ne peut pas échouer : son résultat est ignoré.
    match &case.expectation {
        Expectation::Refused { fault } => {
            let _ = writeln!(text, "load_error = {}", quote(fault));
        }
        Expectation::Runs(execs) => {
            for exec in execs {
                let _ = writeln!(text, "\n[[exec]]\nbudget = {}", exec.budget);
                // La mémoire est écrite creuse : seules les cellules non nulles (B.1).
                let cells: Vec<String> = exec
                    .mem
                    .iter()
                    .enumerate()
                    .filter(|&(_, &value)| value != 0)
                    .map(|(cell, value)| format!("{cell} = {value}"))
                    .collect();
                if !cells.is_empty() {
                    let _ = writeln!(text, "mem = {{ {} }}", cells.join(", "));
                }
                if !exec.answers.is_empty() {
                    let answers: Vec<String> = exec.answers.iter().map(answer_toml).collect();
                    let _ = writeln!(text, "answers = [{}]", answers.join(", "));
                }
            }
        }
    }
    text
}

fn answer_toml(answer: &Answer) -> String {
    match answer {
        Answer::Sense(value) => format!("{{ sense = {value} }}"),
        Answer::SenseFault(fault) => format!("{{ sense_fault = {} }}", quote(fault.as_str())),
        Answer::Act(ok) => format!("{{ act = {ok} }}"),
        Answer::Rand(value) => format!("{{ rand = {value} }}"),
    }
}

/// Une exécution par ligne : le fichier reste lisible sans étaler 256 cellules sur 256 lignes.
fn expected_json(execs: &[ExecCase]) -> String {
    let lines: Vec<String> = execs
        .iter()
        .map(|exec| {
            let calls: Vec<_> = exec.calls.iter().map(Call::to_json).collect();
            let execution =
                json!({"calls": calls, "result": ResultMsg::from_report(&exec.expected)});
            format!("    {execution}")
        })
        .collect();
    format!(
        "{{\n  \"spec_version\": {},\n  \"executions\": [\n{}\n  ]\n}}\n",
        quote(SPEC_VERSION),
        lines.join(",\n")
    )
}
