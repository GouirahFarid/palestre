#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Le codage texte de K.2 (D-017) : le canal seul, puis le serveur à travers lui, tout en mémoire.

mod common;

use std::io::Cursor;

use common::pbc;
use exec::channel::Channel;
use exec::frame::{FrameError, FrameType};
use exec::message::ErrorCode;
use exec::server::{ConnectionEnd, ServerConfig, handle_channel};
use exec::text::{CLIENT_MAX_LINE, TextChannel};
use pbc::Instr as I;

/// Un canal qui lit `input` et écrit dans un tampon.
fn channel(input: &[u8], max_line: usize) -> TextChannel<Cursor<Vec<u8>>, Vec<u8>> {
    TextChannel::new(Cursor::new(input.to_vec()), Vec::new(), max_line)
}

/// Le premier message de `input`, ou l'erreur du canal.
fn recv(input: &str) -> Result<(FrameType, Vec<u8>), FrameError> {
    let frame = channel(input.as_bytes(), CLIENT_MAX_LINE).recv()?;
    Ok((frame.kind, frame.payload))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Sert toute une connexion dont les lignes du client sont écrites d'avance ; rend la fin et les lignes du serveur.
fn serve(input: &str) -> (ConnectionEnd, Vec<String>) {
    let mut channel = channel(input.as_bytes(), CLIENT_MAX_LINE);
    let end = handle_channel(&mut channel, &ServerConfig::default());
    let output = String::from_utf8(channel.into_writer()).unwrap();
    (end, output.lines().map(str::to_string).collect())
}

const OPEN: &str = "OPEN {\"proto\":1}\n";

#[test]
fn every_message_round_trips_through_a_line() {
    for kind in FrameType::ALL {
        let payload: &[u8] = match kind {
            FrameType::Submit => &[0x50, 0x42, 0x43, 0x31, 0x00, 0xFF],
            _ => br#"{"k":7}"#,
        };
        let mut writer = channel(b"", CLIENT_MAX_LINE);
        writer.send(kind, payload).unwrap();
        let line = writer.into_writer();
        assert_eq!(line.iter().filter(|b| **b == b'\n').count(), 1, "{kind:?}");
        let frame = channel(&line, CLIENT_MAX_LINE).recv().unwrap();
        assert_eq!((frame.kind, frame.payload.as_slice()), (kind, payload));
    }
}

#[test]
fn a_line_is_the_name_one_space_and_the_same_json_as_a_frame() {
    let mut writer = channel(b"", CLIENT_MAX_LINE);
    writer.send(FrameType::Sense, br#"{"k":7}"#).unwrap();
    writer.send(FrameType::Rand, b"{}").unwrap();
    assert_eq!(writer.into_writer(), b"SENSE {\"k\":7}\nRAND {}\n");
}

#[test]
fn submit_is_a_json_string_of_hex_read_in_both_cases() {
    let mut writer = channel(b"", CLIENT_MAX_LINE);
    writer.send(FrameType::Submit, &[0x50, 0xAB, 0x0F]).unwrap();
    assert_eq!(writer.into_writer(), b"SUBMIT \"50ab0f\"\n");

    let expected = (FrameType::Submit, vec![0x50, 0xAB, 0x0F]);
    assert_eq!(recv("SUBMIT \"50ab0f\"\n").unwrap(), expected);
    assert_eq!(recv("SUBMIT \"50AB0F\"\n").unwrap(), expected);
    assert_eq!(recv("SUBMIT \"50aB0f\"\n").unwrap(), expected);
}

#[test]
fn a_carriage_return_before_the_line_feed_is_tolerated() {
    let (kind, payload) = recv("OPEN {\"proto\":1}\r\n").unwrap();
    assert_eq!(
        (kind, payload.as_slice()),
        (FrameType::Open, &br#"{"proto":1}"#[..])
    );
}

#[test]
fn only_the_first_space_separates_the_name_from_the_json() {
    let (kind, payload) = recv("OPEN {\"proto\": 1, \"client\": \"a b\"}\n").unwrap();
    assert_eq!(kind, FrameType::Open);
    assert_eq!(payload, br#"{"proto": 1, "client": "a b"}"#);
}

#[test]
fn malformed_lines_are_refused() {
    for line in [
        "\n",                   // ligne vide : pas d'espace
        "OPEN\n",               // pas d'espace
        "open {\"proto\":1}\n", // le nom se compare octet pour octet
        "HELLO {}\n",           // nom inconnu
        " OPEN {}\n",           // le nom est vide
        "SUBMIT {}\n",          // la charge de SUBMIT n'est pas une chaîne
        "SUBMIT 5042\n",        // ni entre guillemets
        "SUBMIT \"504\"\n",     // nombre impair de chiffres
        "SUBMIT \"50zz\"\n",    // pas de l'hexadécimal
        "SUBMIT \"+1\"\n",      // un signe n'est pas un chiffre
    ] {
        assert!(
            matches!(recv(line), Err(FrameError::Malformed(_))),
            "{line:?} aurait dû être refusée"
        );
    }
}

#[test]
fn a_line_over_the_bound_is_refused_without_reading_it_whole() {
    // Exactement à la borne, saut de ligne compris : acceptée.
    let fits = "RAND {}\n";
    assert!(channel(fits.as_bytes(), fits.len()).recv().is_ok());
    // Un octet de trop : refusée, même si le saut de ligne arrive juste après.
    let err = channel(fits.as_bytes(), fits.len() - 1).recv().unwrap_err();
    assert!(matches!(err, FrameError::LineTooLong { max } if max == fits.len() - 1));
    // La borne du client, sur une ligne sans fin : rien n'est accumulé au-delà.
    let endless = vec![b'A'; CLIENT_MAX_LINE * 2];
    let err = channel(&endless, CLIENT_MAX_LINE).recv().unwrap_err();
    assert!(matches!(
        err,
        FrameError::LineTooLong {
            max: CLIENT_MAX_LINE
        }
    ));
}

#[test]
fn a_stream_that_ends_is_closed_not_malformed() {
    // Entre deux lignes, puis au milieu d'une ligne : une trame tronquée, sans `ERROR` (K.8).
    assert!(matches!(recv(""), Err(FrameError::Closed)));
    assert!(matches!(recv("OPEN {\"pro"), Err(FrameError::Closed)));
}

#[test]
fn the_greeting_answers_one_ready_line() {
    let (end, lines) = serve(OPEN);
    assert!(matches!(end, ConnectionEnd::Closed));
    let ready = format!(
        "READY {{\"proto\":1,\"spec\":\"PBC1\",\"spec_version\":\"{}\",\"sessions_max\":16}}",
        pbc::SPEC_VERSION
    );
    assert_eq!(lines, [ready]);
}

#[test]
fn an_execution_with_callbacks_reads_its_answers_from_the_next_lines() {
    let program = hex(&pbc(&[I::Sense(3), I::Trace, I::Rand, I::Trace, I::Halt]));
    let mem = vec!["0"; 256].join(",");
    let input = format!(
        "{OPEN}SUBMIT \"{program}\"\nEXEC {{\"session\":\"1\",\"mem\":[{mem}],\"budget\":1000}}\n\
         SENSED {{\"value\":7}}\nDREW {{\"value\":-2}}\n"
    );
    let (end, lines) = serve(&input);
    assert!(matches!(end, ConnectionEnd::Closed));
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(lines[0].starts_with("READY "));
    assert!(lines[1].starts_with("SESSION {\"session\":\"1\",\"pbc_sha256\":\""));
    assert_eq!(lines[2], "SENSE {\"k\":3}");
    assert_eq!(lines[3], "RAND {}");
    assert!(lines[4].starts_with("RESULT {\"mem\":[0,"));
    assert!(lines[4].ends_with("\"gas_used\":15,\"fault\":null,\"act\":null,\"trace\":[7,-2]}"));
}

#[test]
fn a_malformed_line_is_a_bad_frame_and_ends_the_connection() {
    for bad in ["HELLO {}\n", "SUBMIT\n", "SUBMIT \"zz\"\n", "\n"] {
        // La ligne d'après ne doit jamais être servie.
        let (end, lines) = serve(&format!("{OPEN}{bad}SUBMIT \"00\"\n"));
        assert!(
            matches!(end, ConnectionEnd::Refused(ErrorCode::BadFrame)),
            "{bad:?}"
        );
        assert_eq!(lines.len(), 2, "{bad:?} : {lines:?}");
        assert!(
            lines[1].starts_with("ERROR {\"code\":\"bad_frame\""),
            "{bad:?}"
        );
    }
}

#[test]
fn valid_hex_of_an_unloadable_program_is_a_bad_program() {
    let (end, lines) = serve(&format!("{OPEN}SUBMIT \"00\"\n"));
    assert!(matches!(end, ConnectionEnd::Refused(ErrorCode::BadProgram)));
    assert!(lines[1].starts_with("ERROR {\"code\":\"bad_program\""));
}

#[test]
fn invalid_json_is_a_bad_frame_as_in_binary() {
    let (end, lines) = serve("OPEN {proto}\n");
    assert!(matches!(end, ConnectionEnd::Refused(ErrorCode::BadFrame)));
    assert!(lines[0].starts_with("ERROR {\"code\":\"bad_frame\""));
}

#[test]
fn a_known_name_in_the_wrong_state_is_unexpected() {
    let (end, lines) = serve(&format!("{OPEN}READY {{}}\n"));
    assert!(matches!(
        end,
        ConnectionEnd::Refused(ErrorCode::UnexpectedMessage)
    ));
    assert!(lines[1].starts_with("ERROR {\"code\":\"unexpected_message\""));
}

#[test]
fn a_line_cut_during_an_execution_closes_without_an_error() {
    let program = hex(&pbc(&[I::Rand, I::Halt]));
    let mem = vec!["0"; 256].join(",");
    let input = format!(
        "{OPEN}SUBMIT \"{program}\"\nEXEC {{\"session\":\"1\",\"mem\":[{mem}],\"budget\":10}}\nDREW {{\"val"
    );
    let (end, lines) = serve(&input);
    assert!(matches!(end, ConnectionEnd::Closed));
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[2], "RAND {}");
}

#[test]
fn an_oversized_line_is_a_bad_frame() {
    let input = format!("{OPEN}SUBMIT \"{}\"\n", "00".repeat(CLIENT_MAX_LINE));
    let (end, lines) = serve(&input);
    assert!(matches!(end, ConnectionEnd::Refused(ErrorCode::BadFrame)));
    assert!(lines[1].starts_with("ERROR {\"code\":\"bad_frame\""));
}
