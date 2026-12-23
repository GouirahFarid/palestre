//! `palestre` : la ligne de commande du projet.

mod fuzz;
mod run;
mod tournament;

use std::fs;
use std::io::{self, Write};
use std::net::{TcpListener, ToSocketAddrs};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use agon::CompileError;
use arena::{Config, Map, MatchLog};
use asm::AsmError;
use clap::{ArgAction, Parser, Subcommand};
use corpus::{Backend, Call, InProcess, Remote, check_case, load_corpus};
use exec::message::ResultMsg;
use exec::server::{ConnectionEnd, ServerConfig, serve, serve_concurrent, serve_files};
use pbc::Program;
use verify::Limits;
use vm::{MEM_SIZE, Machine, run_with};

use crate::run::Scripted;

/// La carte par défaut (D-010), embarquée pour que `palestre match` marche depuis n'importe quel dossier.
const DEFAULT_MAP: &str = include_str!("../../../maps/default.map");

#[derive(Parser)]
#[command(
    name = "palestre",
    version,
    about = "Machine virtuelle PBC v1 et ses outils"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Sert le protocole de l'annexe K, sous l'une de ses deux formes (K.0) : `--listen` en TCP et en trames
    /// binaires, ou `--in` et `--out` à travers deux fichiers, une ligne de texte par message (D-017).
    Exec {
        /// Adresse d'écoute, par exemple 127.0.0.1:9000 (port 0 : un port libre choisi par le système).
        #[arg(long, required_unless_present = "input", conflicts_with = "input")]
        listen: Option<String>,
        /// Fichier ou tube nommé d'où lire les messages du client ; ouvert en premier (K.0).
        #[arg(long = "in", value_name = "CHEMIN", requires = "output")]
        input: Option<PathBuf>,
        /// Fichier ou tube nommé où écrire les messages du serveur ; ouvert après `--in`, sans troncature.
        #[arg(long = "out", value_name = "CHEMIN", requires = "input")]
        output: Option<PathBuf>,
        /// Sert les connexions TCP en même temps, un thread par connexion (D-013).
        #[arg(long, conflicts_with = "input")]
        concurrent: bool,
        /// Nombre de sessions qu'une connexion peut ouvrir, annoncé dans READY.
        #[arg(long, default_value_t = 16)]
        sessions_max: u32,
        /// Secondes d'attente d'un client TCP muet avant de le déconnecter ; 0 pour attendre sans limite.
        #[arg(long, default_value_t = 30)]
        read_timeout: u64,
    },
    /// Rejoue les cas d'un corpus (`corpus/FORMAT.md`), dans notre VM ou contre un serveur `palestre exec`.
    Corpus {
        /// Dossier du corpus, qui contient `edge/` et `nominal/`.
        dir: PathBuf,
        /// Adresse d'un serveur `palestre exec` (hôte:port) ; sans elle, les cas tournent dans notre VM.
        #[arg(long)]
        server: Option<String>,
    },
    /// Fuzzing différentiel (D-020) : des programmes tirés d'une graine, exécutés par notre machine puis par une autre.
    Fuzz {
        /// Adresse d'un serveur `palestre exec` (hôte:port) à confronter à notre machine.
        #[arg(long, required_unless_present = "emit", conflicts_with = "emit")]
        server: Option<String>,
        /// Sans serveur : écrit les cas dans ce dossier, au format de `corpus/FORMAT.md`.
        #[arg(long)]
        emit: Option<PathBuf>,
        /// La graine : la même donne les mêmes cas.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Numéro du premier cas.
        #[arg(long, default_value_t = 0)]
        first: u64,
        /// Nombre de cas.
        #[arg(long, default_value_t = 1000)]
        cases: u64,
        /// Dossier où écrire la divergence trouvée, une fois réduite.
        #[arg(long, default_value = "fuzz-divergences")]
        out: PathBuf,
    },
    /// Assemble un fichier texte (syntaxe de D-009) en `.pbc`.
    Asm {
        /// Source de l'assembleur.
        input: PathBuf,
        /// Fichier `.pbc` à écrire.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Affiche un `.pbc` sous forme de texte, qui se réassemble à l'identique.
    Disasm {
        /// Fichier `.pbc` à lire.
        input: PathBuf,
    },
    /// Compile un source `agon` (D-015, D-016) en `.pbc`.
    Compile {
        /// Source `agon`.
        input: PathBuf,
        /// Fichier `.pbc` à écrire.
        #[arg(short, long)]
        output: PathBuf,
        /// Affiche aussi le texte assembleur généré, commenté par lignes du source.
        #[arg(long)]
        emit_asm: bool,
        /// Active les optimisations de D-019 : mêmes rappels, même trace, moins de gaz.
        #[arg(short = 'O', long)]
        optimize: bool,
    },
    /// Vérifie un `.pbc` avant toute exécution (D-014) : sauts, pile et appels, sur tous les chemins.
    Verify {
        /// Fichier `.pbc` à vérifier.
        program: PathBuf,
    },
    /// Exécute un tour en local et affiche `{"calls": […], "result": {…}}`, la forme d'une exécution de
    /// `expected.json`.
    Run {
        /// Fichier `.pbc` à exécuter.
        program: PathBuf,
        /// Budget de gaz du tour, de 1 à 65535.
        #[arg(long, default_value = "1000")]
        budget: NonZeroU16,
        /// Cellule de la mémoire initiale, `K=V` (répétable) ; les autres valent 0.
        #[arg(long = "mem", value_parser = run::pair::<u8, i64>)]
        mem: Vec<(u8, i64)>,
        /// Réponse du capteur K, `K=V` (répétable) ; un capteur absent répond `BadSensor`.
        #[arg(long = "sense", value_parser = run::pair::<u8, i64>)]
        sense: Vec<(u8, i64)>,
        /// Issue de toute action tentée.
        #[arg(long, default_value_t = true, action = ArgAction::Set)]
        act: bool,
        /// Valeur rendue par `RAND`, dans l'ordre (répétable) ; ensuite `RAND` rend 0.
        #[arg(long = "rand", allow_negative_numbers = true)]
        rand: Vec<i64>,
    },
    /// Joue un match entre deux agents `.pbc` (annexe E) et affiche le vainqueur.
    Match {
        /// Programme de l'agent 0, qui part de la case `A`.
        a: PathBuf,
        /// Programme de l'agent 1, qui part de la case `B`.
        b: PathBuf,
        /// Carte à jouer (format de D-010) ; sans elle, `maps/default.map`.
        #[arg(long)]
        map: Option<PathBuf>,
        /// Graine du générateur qui répond aux `RAND`.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Nombre maximal de tours (E.5).
        #[arg(long, default_value_t = 500)]
        turns: u32,
        /// Énergie de départ des deux agents.
        #[arg(long, default_value_t = 100)]
        energy: i64,
        /// Fichier où écrire le journal du match, en JSON.
        #[arg(long)]
        log: Option<PathBuf>,
    },
    /// Écrit le rejeu visuel d'un match : une page HTML statique, sans script, tirée du journal (D-023).
    Replay {
        /// Journal du match, écrit par `palestre match --log`.
        input: PathBuf,
        /// Page HTML à écrire.
        #[arg(short, long)]
        output: PathBuf,
        /// Durée d'une image pendant la lecture, en millisecondes.
        #[arg(long, default_value_t = 400)]
        step_ms: u32,
    },
    /// Joue un tournoi : chaque paire d'agents se rencontre des deux côtés, sur chaque carte et chaque graine (D-018).
    Tournament {
        /// Programmes `.pbc` des agents, deux au moins ; le nom d'un agent est celui de son fichier.
        #[arg(required = true, num_args = 2..)]
        agents: Vec<PathBuf>,
        /// Carte à jouer (répétable) ; sans elle, `maps/default.map`.
        #[arg(long)]
        map: Vec<PathBuf>,
        /// Nombre de graines : les matches sont joués avec les graines 0 à N − 1.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        seeds: u64,
        /// Nombre maximal de tours de chaque match (E.5).
        #[arg(long, default_value_t = 500)]
        turns: u32,
        /// Énergie de départ des agents.
        #[arg(long, default_value_t = 100)]
        energy: i64,
        /// Affiche aussi une ligne par match, avec sa carte et sa graine.
        #[arg(long)]
        details: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Exec {
            listen,
            input,
            output,
            concurrent,
            sessions_max,
            read_timeout,
        } => {
            let config = ServerConfig {
                sessions_max,
                read_timeout: (read_timeout > 0).then(|| Duration::from_secs(read_timeout)),
            };
            // clap garantit l'une des deux formes : `--listen`, ou `--in` avec `--out`.
            match (listen, input, output) {
                (_, Some(input), Some(output)) => exec_files(&input, &output, &config),
                (Some(listen), _, _) => exec(&listen, concurrent, &config),
                _ => {
                    eprintln!("palestre exec : il faut --listen, ou --in et --out");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Corpus { dir, server } => corpus(&dir, server.as_deref()),
        Command::Fuzz {
            server,
            emit,
            seed,
            first,
            cases,
            out,
        } => match (server, emit) {
            (Some(server), _) => fuzz::against(&server, &out, seed, first, cases),
            (None, Some(dir)) => fuzz::emit(&dir, seed, first, cases),
            // `clap` exige l'un des deux.
            (None, None) => ExitCode::FAILURE,
        },
        Command::Asm { input, output } => asm(&input, &output),
        Command::Disasm { input } => disasm(&input),
        Command::Compile {
            input,
            output,
            emit_asm,
            optimize,
        } => compile(&input, &output, emit_asm, optimize),
        Command::Verify { program } => verify_program(&program),
        Command::Run {
            program,
            budget,
            mem,
            sense,
            act,
            rand,
        } => run(&program, budget, &mem, Scripted::new(&sense, act, &rand)),
        Command::Match {
            a,
            b,
            map,
            seed,
            turns,
            energy,
            log,
        } => play_match(
            [&a, &b],
            map.as_deref(),
            &Config {
                seed,
                turns_max: turns,
                initial_energy: energy,
                ..Config::default()
            },
            log.as_deref(),
        ),
        Command::Replay {
            input,
            output,
            step_ms,
        } => replay_match(&input, &output, step_ms),
        Command::Tournament {
            agents,
            map,
            seeds,
            turns,
            energy,
            details,
        } => tournament::tournament(
            &agents,
            &map,
            seeds,
            &Config {
                turns_max: turns,
                initial_energy: energy,
                ..Config::default()
            },
            details,
        ),
    }
}

/// Le bilan du match : tours joués, état final de chaque agent, vainqueur ou match nul.
fn play_match(
    agents: [&Path; 2],
    map: Option<&Path>,
    config: &Config,
    log: Option<&Path>,
) -> ExitCode {
    let [a, b] = agents;
    let (a, b) = match (load("match", a), load("match", b)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(code), _) | (_, Err(code)) => return code,
    };
    let text = match map {
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => return fail("match", path, error),
        },
        None => DEFAULT_MAP.to_string(),
    };
    let map = match Map::parse(&text) {
        Ok(map) => map,
        Err(error) => return fail("match", map.unwrap_or(Path::new("carte par défaut")), error),
    };
    let result = arena::play([&a, &b], &map, config);
    if let Some(path) = log {
        let written = result
            .to_json()
            .map_err(io::Error::other)
            .and_then(|json| fs::write(path, json));
        if let Err(error) = written {
            return fail("match", path, error);
        }
    }
    println!("tours joués : {}", result.turns.len());
    for agent in &result.final_state.agents {
        let faults = result
            .turns
            .iter()
            .flat_map(|turn| &turn.agents)
            .filter(|played| played.id == agent.id && played.fault.is_some())
            .count();
        let state = if agent.alive { "vivant" } else { "mort" };
        println!(
            "agent {} : ({}, {}) énergie {}, porté {}, {state}, {faults} faute(s)",
            agent.id, agent.x, agent.y, agent.energy, agent.carried
        );
    }
    match result.winner {
        Some(id) => println!("vainqueur : agent {id}"),
        None => println!("match nul"),
    }
    ExitCode::SUCCESS
}

/// Une erreur s'affiche `fichier:ligne : message`, comme celles d'un compilateur.
fn asm(input: &Path, output: &Path) -> ExitCode {
    let source = match fs::read_to_string(input) {
        Ok(source) => source,
        Err(error) => return fail("asm", input, error),
    };
    match asm::assemble(&source) {
        Ok(program) => match fs::write(output, program.to_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail("asm", output, error),
        },
        // Ligne 0 : une erreur sur le programme entier (code vide, trop de constantes…).
        Err(AsmError { line: 0, kind }) => fail("asm", input, kind),
        Err(AsmError { line, kind }) => {
            eprintln!("{}:{line} : {kind}", input.display());
            ExitCode::FAILURE
        }
    }
}

fn disasm(input: &Path) -> ExitCode {
    match load("disasm", input) {
        Ok(program) => {
            print!("{}", asm::disassemble(&program));
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

/// Une erreur s'affiche `fichier:ligne : message`, comme celles de `palestre asm` ; rien n'est écrit.
fn compile(input: &Path, output: &Path, emit_asm: bool, optimize: bool) -> ExitCode {
    let source = match fs::read_to_string(input) {
        Ok(source) => source,
        Err(error) => return fail("compile", input, error),
    };
    if emit_asm {
        let text = if optimize {
            agon::compile_to_asm_optimized(&source)
        } else {
            agon::compile_to_asm(&source)
        };
        match text {
            Ok(text) => print!("{text}"),
            Err(error) => return compile_error(input, &error),
        }
    }
    let program = if optimize {
        agon::compile_optimized(&source)
    } else {
        agon::compile(&source)
    };
    match program {
        Ok(program) => match fs::write(output, program.to_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail("compile", output, error),
        },
        Err(error) => compile_error(input, &error),
    }
}

/// La ligne 0 désigne le programme entier : il n'y a pas de ligne à montrer.
fn compile_error(input: &Path, error: &CompileError) -> ExitCode {
    match error.line {
        0 => fail("compile", input, &error.message),
        line => {
            eprintln!("{}:{line} : {}", input.display(), error.message);
            ExitCode::FAILURE
        }
    }
}

/// Une ligne par faute possible (`0x0008 StackUnderflow`), puis les bornes. Le code de sortie vaut 1 dès que le
/// programme n'est pas sûr, y compris quand l'analyse n'a pas pu tout explorer.
fn verify_program(path: &Path) -> ExitCode {
    let program = match load("verify", path) {
        Ok(program) => program,
        Err(code) => return code,
    };
    let verdict = verify::verify(&program);
    for issue in &verdict.issues {
        println!("{:#06x} {}", issue.pc, issue.fault);
    }
    println!(
        "pile max : {}, appels max : {}, états : {}",
        verdict.max_stack, verdict.max_frames, verdict.states
    );
    if !verdict.complete {
        println!(
            "analyse incomplète : limite de {} états atteinte",
            Limits::default().max_states
        );
    }
    if verdict.is_safe() {
        println!("sûr : aucune faute structurelle possible");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run(path: &Path, budget: NonZeroU16, cells: &[(u8, i64)], mut env: Scripted) -> ExitCode {
    let program = match load("run", path) {
        Ok(program) => program,
        Err(code) => return code,
    };
    let mut mem = [0; MEM_SIZE];
    for &(k, v) in cells {
        if let Some(cell) = mem.get_mut(usize::from(k)) {
            *cell = v;
        }
    }
    let report = run_with(Machine::new(&program, mem, budget), &mut env);
    let calls: Vec<_> = env.calls().iter().map(Call::to_json).collect();
    let execution = serde_json::json!({"calls": calls, "result": ResultMsg::from_report(&report)});
    println!("{execution}");
    ExitCode::SUCCESS
}

/// Lit et charge un `.pbc` ; en cas d'échec, l'erreur est déjà affichée.
fn load(command: &str, path: &Path) -> Result<Program, ExitCode> {
    let bytes = fs::read(path).map_err(|error| fail(command, path, error))?;
    Program::load(&bytes).map_err(|error| fail(command, path, error))
}

/// Lit un journal de match et écrit sa page de rejeu. Le match n'est pas rejoué : seul le journal est lu (D-023).
fn replay_match(input: &Path, output: &Path, step_ms: u32) -> ExitCode {
    let text = match fs::read_to_string(input) {
        Ok(text) => text,
        Err(error) => return fail("replay", input, error),
    };
    let log = match MatchLog::from_json(&text) {
        Ok(log) => log,
        Err(error) => return fail("replay", input, error),
    };
    let page = replay::render(&log, &replay::Options { step_ms });
    if let Err(error) = fs::write(output, &page) {
        return fail("replay", output, error);
    }
    println!(
        "rejeu écrit : {} ({} tours, {} octets)",
        output.display(),
        log.turns.len(),
        page.len()
    );
    ExitCode::SUCCESS
}

fn fail(command: &str, path: &Path, error: impl std::fmt::Display) -> ExitCode {
    eprintln!("palestre {command} : {} : {error}", path.display());
    ExitCode::FAILURE
}

/// Le serveur `palestre exec` désigné par `server` (hôte:port) ; en cas d'échec, l'erreur est déjà affichée.
fn remote(command: &str, server: &str) -> Result<Remote, ExitCode> {
    match server.to_socket_addrs().map(|mut addrs| addrs.next()) {
        Ok(Some(addr)) => Ok(Remote::new(addr)),
        Ok(None) => {
            eprintln!("palestre {command} : {server} ne désigne aucune adresse");
            Err(ExitCode::FAILURE)
        }
        Err(error) => {
            eprintln!("palestre {command} : adresse {server} : {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// Une ligne `OK`/`KO` par cas, puis le bilan. Le code de sortie vaut 1 dès qu'un cas échoue.
fn corpus(dir: &Path, server: Option<&str>) -> ExitCode {
    let cases = match load_corpus(dir) {
        Ok(cases) => cases,
        Err(error) => {
            eprintln!("palestre corpus : {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut backend: Box<dyn Backend> = match server {
        None => Box::new(InProcess),
        Some(server) => match remote("corpus", server) {
            Ok(remote) => Box::new(remote),
            Err(code) => return code,
        },
    };
    let mut passed = 0usize;
    for case in &cases {
        match check_case(case, backend.as_mut()) {
            Ok(()) => {
                passed += 1;
                println!("OK  {}", case.name);
            }
            Err(failure) => println!("KO  {failure}"),
        }
    }
    println!("{passed}/{} cas conformes", cases.len());
    if passed == cases.len() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// La forme fichiers (K.0) : une connexion, puis le processus se termine. Le code de sortie vaut 0 quand la connexion
/// s'est finie par la fin du flux ou par une `ERROR` envoyée, 1 si un fichier ne s'ouvre pas ou si une écriture échoue.
fn exec_files(input: &Path, output: &Path, config: &ServerConfig) -> ExitCode {
    match serve_files(input, output, config) {
        Ok(end) => {
            eprintln!("palestre exec : {end}");
            match end {
                ConnectionEnd::Closed | ConnectionEnd::Refused(_) => ExitCode::SUCCESS,
                ConnectionEnd::Io(_) => ExitCode::FAILURE,
            }
        }
        Err(error) => {
            eprintln!(
                "palestre exec : impossible d'ouvrir {} ou {} : {error}",
                input.display(),
                output.display()
            );
            ExitCode::FAILURE
        }
    }
}

fn exec(listen: &str, concurrent: bool, config: &ServerConfig) -> ExitCode {
    let listener = match TcpListener::bind(listen) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("palestre exec : impossible d'écouter sur {listen} : {error}");
            return ExitCode::FAILURE;
        }
    };
    // L'adresse effective, utile avec le port 0 : c'est elle que lisent les tests.
    let announced = listener.local_addr().and_then(|addr| {
        let mut stdout = io::stdout();
        writeln!(stdout, "palestre exec : écoute sur {addr}")?;
        stdout.flush()
    });
    if let Err(error) = announced {
        eprintln!("palestre exec : {error}");
        return ExitCode::FAILURE;
    }
    let served = if concurrent {
        serve_concurrent(listener, config)
    } else {
        serve(listener, config)
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("palestre exec : {error}");
            ExitCode::FAILURE
        }
    }
}
