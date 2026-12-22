#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Les deux codages de K.2 portent les mêmes messages (D-017) : pour chaque exécution du corpus public, le serveur
//! envoie en texte exactement les charges JSON qu'il envoie en trames binaires, dans le même ordre.

use std::io::{self, Cursor, Read, Write};
use std::path::PathBuf;

use corpus::{Answer, Case, ExecCase, Expectation, load_corpus};
use exec::channel::Channel;
use exec::frame::{FrameError, FrameType, SERVER_MAX_LEN, read_frame, write_frame};
use exec::message::{self, Acted, Drew, Exec, Open, Sensed};
use exec::server::{ServerConfig, handle_channel, handle_connection};
use exec::text::{CLIENT_MAX_LINE, SERVER_MAX_LINE, TextChannel};

type Message = (FrameType, Vec<u8>);

/// Un flux en mémoire : le serveur lit `input` et écrit dans `output`.
struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Duplex {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn cases() -> Vec<Case> {
    load_corpus(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")).unwrap()
}

/// Tout ce qu'un client envoie pour une exécution, réponses aux rappels comprises : elles ne dépendent pas de ce que
/// le serveur demande, donc elles peuvent être écrites d'avance, comme dans un fichier `--in`.
fn client_messages(program: &[u8], exec: &ExecCase) -> Vec<Message> {
    let json = |kind, payload: Vec<u8>| (kind, payload);
    let mut messages = vec![
        json(
            FrameType::Open,
            message::to_json(&Open {
                proto: 1,
                client: None,
            })
            .unwrap(),
        ),
        (FrameType::Submit, program.to_vec()),
        json(
            FrameType::Exec,
            message::to_json(&Exec {
                session: "1".to_string(),
                mem: exec.mem.to_vec(),
                budget: i64::from(exec.budget.get()),
            })
            .unwrap(),
        ),
    ];
    for answer in &exec.answers {
        messages.push(match *answer {
            Answer::Sense(value) => json(
                FrameType::Sensed,
                message::to_json(&Sensed::from_answer(Ok(value))).unwrap(),
            ),
            Answer::SenseFault(fault) => json(
                FrameType::Sensed,
                message::to_json(&Sensed::from_answer(Err(fault))).unwrap(),
            ),
            Answer::Act(ok) => json(FrameType::Acted, message::to_json(&Acted { ok }).unwrap()),
            Answer::Rand(value) => {
                json(FrameType::Drew, message::to_json(&Drew { value }).unwrap())
            }
        });
    }
    messages
}

/// Ce que le serveur répond en trames binaires.
fn over_binary(messages: &[Message]) -> Vec<Message> {
    let mut input = Vec::new();
    for (kind, payload) in messages {
        write_frame(&mut input, *kind, payload).unwrap();
    }
    let mut stream = Duplex {
        input: Cursor::new(input),
        output: Vec::new(),
    };
    handle_connection(&mut stream, &ServerConfig::default());

    let mut output = Cursor::new(stream.output);
    let mut received = Vec::new();
    loop {
        match read_frame(&mut output, SERVER_MAX_LEN) {
            Ok(frame) => received.push((frame.kind, frame.payload)),
            Err(FrameError::Closed) => return received,
            Err(error) => panic!("{error}"),
        }
    }
}

/// Ce que le serveur répond en lignes de texte.
fn over_text(messages: &[Message]) -> Vec<Message> {
    let mut client = TextChannel::new(io::empty(), Vec::new(), SERVER_MAX_LINE);
    for (kind, payload) in messages {
        client.send(*kind, payload).unwrap();
    }
    let mut server = TextChannel::new(
        Cursor::new(client.into_writer()),
        Vec::new(),
        CLIENT_MAX_LINE,
    );
    handle_channel(&mut server, &ServerConfig::default());

    let mut output = TextChannel::new(
        Cursor::new(server.into_writer()),
        Vec::new(),
        SERVER_MAX_LINE,
    );
    let mut received = Vec::new();
    loop {
        match output.recv() {
            Ok(frame) => received.push((frame.kind, frame.payload)),
            Err(FrameError::Closed) => return received,
            Err(error) => panic!("{error}"),
        }
    }
}

#[test]
fn text_and_binary_carry_the_same_messages_on_the_public_corpus() {
    let mut executions = 0;
    for case in cases() {
        let Expectation::Runs(execs) = &case.expectation else {
            continue;
        };
        for exec in execs {
            let messages = client_messages(&case.program, exec);
            let binary = over_binary(&messages);
            let text = over_text(&messages);
            assert_eq!(text, binary, "{}", case.name);
            assert_eq!(
                binary.last().map(|(kind, _)| *kind),
                Some(FrameType::Result),
                "{}",
                case.name
            );
            executions += 1;
        }
    }
    assert_eq!(executions, 68);
}

#[test]
fn a_refused_program_is_refused_the_same_way_in_both_codings() {
    let mut refusals = 0;
    for case in cases() {
        let Expectation::Refused { .. } = &case.expectation else {
            continue;
        };
        let messages = [
            (FrameType::Open, br#"{"proto":1}"#.to_vec()),
            (FrameType::Submit, case.program.clone()),
        ];
        let binary = over_binary(&messages);
        assert_eq!(over_text(&messages), binary, "{}", case.name);
        let (kind, payload) = binary.last().unwrap();
        assert_eq!(*kind, FrameType::Error, "{}", case.name);
        assert!(
            payload.starts_with(br#"{"code":"bad_program""#),
            "{}",
            case.name
        );
        refusals += 1;
    }
    assert_eq!(refusals, 3);
}
