#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! `palestre fuzz` (D-020), de bout en bout : écrire des cas, confronter notre serveur, et trouver une machine fausse.

use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::thread;

use exec::frame::{CLIENT_MAX_LEN, FrameType, SERVER_MAX_LEN, read_frame, write_frame};

const BIN: &str = env!("CARGO_BIN_EXE_palestre");

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("palestre-cli-fuzz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn palestre(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Lance `palestre exec` sur un port libre et rend le processus et l'adresse annoncée.
fn server() -> (Child, String) {
    let mut child = Command::new(BIN)
        .args(["exec", "--listen", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    (child, line.trim().rsplit(' ').next().unwrap().to_string())
}

/// Une machine fausse sans toucher à la VM : un relais devant notre serveur, qui change le signe de chaque valeur
/// tracée dans les `RESULT`. Sous K, chaque trame du client reçoit exactement une trame du serveur.
fn wrong_server(upstream: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for client in listener.incoming() {
            let (mut client, mut server) =
                (client.unwrap(), TcpStream::connect(&upstream).unwrap());
            while let Ok(request) = read_frame(&mut client, CLIENT_MAX_LEN) {
                write_frame(&mut server, request.kind, &request.payload).unwrap();
                let Ok(mut answer) = read_frame(&mut server, SERVER_MAX_LEN) else {
                    break;
                };
                if answer.kind == FrameType::Result {
                    let mut result: serde_json::Value =
                        serde_json::from_slice(&answer.payload).unwrap();
                    for value in result["trace"].as_array_mut().unwrap() {
                        *value = value.as_i64().unwrap().wrapping_neg().into();
                    }
                    answer.payload = serde_json::to_vec(&result).unwrap();
                }
                if write_frame(&mut client, answer.kind, &answer.payload).is_err() {
                    break;
                }
            }
        }
    });
    addr
}

#[test]
fn emit_writes_cases_that_the_corpus_command_replays() {
    let dir = temp("emit");
    let path = dir.to_str().unwrap();
    let out = palestre(&["fuzz", "--emit", path, "--seed", "3", "--cases", "40"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).starts_with("40 cas, "),
        "{}",
        text(&out.stdout)
    );

    let replay = palestre(&["corpus", path]);
    assert!(
        text(&replay.stdout).contains("40/40 cas conformes"),
        "{}",
        text(&replay.stdout)
    );

    // La même graine récrit les mêmes fichiers, et `--first` retrouve un cas seul.
    let read = |root: &PathBuf, file: &str| {
        std::fs::read(root.join("edge/fuzz-s3-000017").join(file)).unwrap()
    };
    let alone = temp("emit-one");
    let again = palestre(&[
        "fuzz",
        "--emit",
        alone.to_str().unwrap(),
        "--seed",
        "3",
        "--first",
        "17",
        "--cases",
        "1",
    ]);
    assert!(again.status.success());
    assert_eq!(std::fs::read_dir(alone.join("edge")).unwrap().count(), 1);
    for file in ["case.toml", "program.pbc"] {
        assert_eq!(read(&alone, file), read(&dir, file), "{file}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&alone).unwrap();
}

#[test]
fn our_own_server_shows_no_divergence() {
    let (mut child, addr) = server();
    let out = palestre(&["fuzz", "--server", &addr, "--seed", "5", "--cases", "150"]);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert!(
        text(&out.stdout)
            .trim_end()
            .ends_with(": aucune divergence"),
        "{}",
        text(&out.stdout)
    );
}

#[test]
fn a_wrong_server_is_found_and_the_case_is_reduced_and_written() {
    let (mut child, upstream) = server();
    let wrong = wrong_server(upstream);
    let dir = temp("found");
    let out = palestre(&[
        "fuzz",
        "--server",
        &wrong,
        "--seed",
        "5",
        "--cases",
        "500",
        "--out",
        dir.to_str().unwrap(),
    ]);
    child.kill().unwrap();
    child.wait().unwrap();
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("DIVERGENCE  fuzz-s5-"), "{stdout}");
    assert!(stdout.contains("trace ["), "{stdout}");
    assert!(
        stdout.contains("TRACE"),
        "le programme réduit est affiché : {stdout}"
    );
    assert!(
        stdout.contains("pour reprendre après ce cas : --seed 5 --first "),
        "{stdout}"
    );

    // Un seul cas écrit : celui qui diverge, réduit à une valeur empilée puis tracée.
    let written: Vec<PathBuf> = std::fs::read_dir(dir.join("edge"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let [case] = written.as_slice() else {
        panic!("{written:?}");
    };
    let program = pbc::Program::load(&std::fs::read(case.join("program.pbc")).unwrap()).unwrap();
    assert!(program.code().len() <= 4, "{:02x?}", program.code());
    assert!(program.constants().is_empty());
    // Ce qu'il attend est ce que fait notre machine.
    let replay = palestre(&["corpus", dir.to_str().unwrap()]);
    assert!(
        text(&replay.stdout).contains("1/1 cas conformes"),
        "{}",
        text(&replay.stdout)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fuzz_needs_a_server_or_a_folder_and_says_when_the_server_is_away() {
    assert_eq!(palestre(&["fuzz"]).status.code(), Some(2));
    assert_eq!(
        palestre(&["fuzz", "--server", "127.0.0.1:1", "--emit", "x"])
            .status
            .code(),
        Some(2)
    );
    // Un port où personne n'écoute : une erreur de transport, pas une divergence.
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let out = palestre(&["fuzz", "--server", &free, "--cases", "5"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        !text(&out.stdout).contains("DIVERGENCE"),
        "{}",
        text(&out.stdout)
    );
    assert!(
        text(&out.stderr).contains("palestre fuzz : cas 0 : transport"),
        "{}",
        text(&out.stderr)
    );
}
