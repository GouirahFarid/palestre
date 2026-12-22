#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use exec::frame::{FrameType, SERVER_MAX_LEN, read_frame, write_frame};

/// Lance `palestre exec` sur un port libre et rend le processus et l'adresse annoncée.
fn spawn(extra: &[&str]) -> (Child, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_palestre"))
        .args(["exec", "--listen", "127.0.0.1:0"])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let addr = line.trim().rsplit(' ').next().unwrap().to_string();
    (child, addr)
}

/// `OPEN`, puis le type de la trame reçue en réponse ; échoue au bout de deux secondes sans réponse.
fn open(addr: &str) -> FrameType {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    write_frame(&mut stream, FrameType::Open, br#"{"proto":1}"#).unwrap();
    read_frame(&mut stream, SERVER_MAX_LEN).unwrap().kind
}

#[test]
fn exec_subcommand_listens_and_answers() {
    let (mut child, addr) = spawn(&[]);
    assert_eq!(open(&addr), FrameType::Ready);
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn concurrent_flag_serves_a_client_while_another_is_silent() {
    let (mut child, addr) = spawn(&["--concurrent", "--read-timeout", "0"]);
    let _silent = TcpStream::connect(&addr).unwrap();
    assert_eq!(open(&addr), FrameType::Ready);
    child.kill().unwrap();
    child.wait().unwrap();
}

/// `palestre exec --in <in> --out <out>` sur deux fichiers ordinaires ; rend le code de sortie et les lignes écrites.
fn exec_files(name: &str, input: &str) -> (Option<i32>, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("palestre-cli-exec-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (path_in, path_out) = (dir.join("in"), dir.join("out"));
    fs::write(&path_in, input).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_palestre"))
        .arg("exec")
        .arg("--in")
        .arg(&path_in)
        .arg("--out")
        .arg(&path_out)
        .stderr(Stdio::null())
        .status()
        .unwrap();
    let output = fs::read_to_string(&path_out).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    (status.code(), output.lines().map(str::to_string).collect())
}

#[test]
fn exec_in_out_serves_one_connection_through_two_files() {
    // En-tête de A.1 (magique, version 1, flags 0, aucune constante, 5 octets de code), puis PUSHI16 5 ; TRACE ; HALT.
    let program = "504243310100000000000005020005f000";
    let mem = vec!["0"; 256].join(",");
    let input = format!(
        "OPEN {{\"proto\":1}}\nSUBMIT \"{program}\"\nEXEC {{\"session\":\"1\",\"mem\":[{mem}],\"budget\":1000}}\n"
    );
    let (code, lines) = exec_files("ok", &input);
    assert_eq!(code, Some(0));
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("READY {\"proto\":1,\"spec\":\"PBC1\""));
    assert!(lines[1].starts_with("SESSION {\"session\":\"1\""));
    assert!(lines[1].ends_with("\"code_len\":5}"));
    assert!(lines[2].ends_with("\"gas_used\":2,\"fault\":null,\"act\":null,\"trace\":[5]}"));
}

#[test]
fn exec_in_out_answers_a_bad_line_then_ends_cleanly() {
    let (code, lines) = exec_files("bad", "OPEN {\"proto\":1}\nBONJOUR {}\nSUBMIT \"00\"\n");
    assert_eq!(code, Some(0));
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].starts_with("ERROR {\"code\":\"bad_frame\""));
}

#[test]
fn exec_in_out_does_not_truncate_the_output_file() {
    // K.0 : `--out` s'ouvre sans troncature. Un fichier plus long que la réponse garde donc sa fin.
    let dir = std::env::temp_dir().join(format!("palestre-cli-exec-keep-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (path_in, path_out) = (dir.join("in"), dir.join("out"));
    fs::write(&path_in, "").unwrap();
    fs::write(&path_out, "déjà là\n").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_palestre"))
        .arg("exec")
        .arg("--in")
        .arg(&path_in)
        .arg("--out")
        .arg(&path_out)
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert_eq!(fs::read_to_string(&path_out).unwrap(), "déjà là\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn exec_needs_exactly_one_of_its_two_forms() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_palestre"))
            .arg("exec")
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(run(&[]), Some(2));
    assert_eq!(run(&["--in", "a"]), Some(2));
    assert_eq!(run(&["--out", "b"]), Some(2));
    assert_eq!(
        run(&["--listen", "127.0.0.1:0", "--in", "a", "--out", "b"]),
        Some(2)
    );
    assert_eq!(run(&["--in", "a", "--out", "b", "--concurrent"]), Some(2));
    // Un `--in` qui n'existe pas : les arguments sont bons, c'est l'ouverture qui échoue.
    assert_eq!(
        run(&["--in", "/nonexistent/in", "--out", "/nonexistent/out"]),
        Some(1)
    );
}
