//! `palestre fuzz` : le fuzzing différentiel (D-020). Les cas viennent de `corpus::generate` ; ici on choisit quoi en
//! faire : les confronter à un serveur, ou les écrire pour qu'un autre groupe les rejoue chez lui.

use std::path::Path;
use std::process::ExitCode;

use corpus::{Case, Expectation, check_case, generate, minimize, write_case};
use pbc::Program;

use crate::remote;

/// Les cas `first..first + cases` de la graine, dans l'ordre. Un cas que le générateur ne sait pas construire arrête
/// tout : cela ne se produit pas (voir `corpus::generate`).
fn generated(
    seed: u64,
    first: u64,
    cases: u64,
) -> impl Iterator<Item = Result<(u64, Case), ExitCode>> {
    (first..first.saturating_add(cases)).map(move |index| {
        generate(seed, index)
            .map(|case| (index, case))
            .map_err(|error| {
                eprintln!("palestre fuzz : cas {index} : {error}");
                ExitCode::FAILURE
            })
    })
}

/// Ce qu'une série de cas contenait, pour le bilan.
#[derive(Default)]
struct Tally {
    cases: u64,
    executions: usize,
    refusals: u64,
}

impl Tally {
    fn count(&mut self, case: &Case) {
        self.cases += 1;
        match &case.expectation {
            Expectation::Refused { .. } => self.refusals += 1,
            Expectation::Runs(execs) => self.executions += execs.len(),
        }
    }
}

impl std::fmt::Display for Tally {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} cas, {} exécutions, {} refus de chargement",
            self.cases, self.executions, self.refusals
        )
    }
}

/// Écrit les cas dans `dir/edge/`, là où `palestre corpus` et `demo-exec.py` les cherchent.
pub fn emit(dir: &Path, seed: u64, first: u64, cases: u64) -> ExitCode {
    let root = dir.join("edge");
    let mut tally = Tally::default();
    for item in generated(seed, first, cases) {
        let (_, case) = match item {
            Ok(item) => item,
            Err(code) => return code,
        };
        if let Err(error) = write_case(&root, &case) {
            eprintln!("palestre fuzz : {} : {error}", root.display());
            return ExitCode::FAILURE;
        }
        tally.count(&case);
    }
    println!("{tally} écrits dans {}", root.display());
    println!("le résultat attendu de chaque cas est ce que fait notre machine, pas une référence");
    ExitCode::SUCCESS
}

fn code_len(case: &Case) -> usize {
    Program::load(&case.program).map_or(0, |program| program.code().len())
}

/// Rejoue chaque cas contre le serveur et s'arrête à la première divergence : elle est réduite, écrite dans
/// `out/edge/`, et le code de sortie vaut 1. Une erreur de transport arrête aussi, sans rien écrire.
pub fn against(server: &str, out: &Path, seed: u64, first: u64, cases: u64) -> ExitCode {
    let mut backend = match remote("fuzz", server) {
        Ok(backend) => backend,
        Err(code) => return code,
    };
    println!(
        "graine {seed}, cas {first} à {}, contre {server}",
        first.saturating_add(cases).saturating_sub(1)
    );
    let mut tally = Tally::default();
    for item in generated(seed, first, cases) {
        let (index, case) = match item {
            Ok(item) => item,
            Err(code) => return code,
        };
        let failure = match check_case(&case, &mut backend) {
            Ok(()) => {
                tally.count(&case);
                continue;
            }
            Err(failure) => failure,
        };
        if let corpus::Reason::Backend(error) = &failure.reason {
            eprintln!("palestre fuzz : cas {index} : {error}");
            return ExitCode::FAILURE;
        }
        println!("{tally} : aucune divergence avant le cas {index}");
        println!("DIVERGENCE  {failure}");
        println!("            (ce que fait le serveur, au lieu de ce que fait notre machine)");
        let reduced = minimize(&case, &failure, &mut backend);
        if let Err(again) = check_case(&reduced, &mut backend) {
            println!("réduit      {again}");
        }
        println!(
            "            code de {} octet(s), réduit à {}",
            code_len(&case),
            code_len(&reduced)
        );
        if let Ok(program) = Program::load(&reduced.program) {
            for line in asm::disassemble(&program).lines() {
                println!("            | {line}");
            }
        }
        match write_case(&out.join("edge"), &reduced) {
            Ok(dir) => println!("écrit dans  {}", dir.display()),
            Err(error) => eprintln!("palestre fuzz : {} : {error}", out.display()),
        }
        println!(
            "pour reprendre après ce cas : --seed {seed} --first {}",
            index.saturating_add(1)
        );
        return ExitCode::FAILURE;
    }
    println!("{tally} : aucune divergence");
    ExitCode::SUCCESS
}
