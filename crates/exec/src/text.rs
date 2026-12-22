//! Le codage texte de K.2 (D-017) : une ligne `NOM JSON` par message, pour `palestre exec --in <in> --out <out>`.
//!
//! Seul `SUBMIT` change de forme : sa charge est une chaîne JSON qui porte le `.pbc` en hexadécimal. Le canal la
//! décode, si bien qu'au-dessus de lui un `SUBMIT` porte les octets bruts, comme en binaire.

use std::io::{self, BufRead, BufReader, Read, Write};

use crate::channel::Channel;
use crate::frame::{Frame, FrameError, FrameType};

/// Borne d'une ligne du client vers le serveur, saut de ligne compris : `2 × 98307 + 64` (K.2).
pub const CLIENT_MAX_LINE: usize = 196_678;
/// Borne d'une ligne du serveur vers le client, saut de ligne compris : `4194304 + 64` (K.2).
pub const SERVER_MAX_LINE: usize = 4_194_368;

/// Un lecteur et un écrivain séparés : les deux fichiers de `--in` et `--out`, ou deux tampons dans les tests.
pub struct TextChannel<R, W> {
    reader: BufReader<R>,
    writer: W,
    /// La borne d'une ligne reçue : elle dépend du sens.
    max_line: usize,
}

impl<R: Read, W: Write> TextChannel<R, W> {
    pub fn new(reader: R, writer: W, max_line: usize) -> TextChannel<R, W> {
        TextChannel {
            reader: BufReader::new(reader),
            writer,
            max_line,
        }
    }

    /// Rend l'écrivain, pour lire dans un test ce qui a été envoyé.
    pub fn into_writer(self) -> W {
        self.writer
    }

    /// La ligne suivante, sans son saut de ligne ni le `\r` qui le précède. `take` empêche de consommer plus que la
    /// borne : une ligne trop longue est refusée sans être lue jusqu'au bout.
    fn read_line(&mut self) -> Result<Vec<u8>, FrameError> {
        let limit = u64::try_from(self.max_line).unwrap_or(u64::MAX);
        let mut line = Vec::new();
        (&mut self.reader)
            .take(limit)
            .read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            // Pas de saut de ligne : la borne est atteinte, ou le flux s'est arrêté, avant la ligne ou au milieu.
            return Err(if line.len() >= self.max_line {
                FrameError::LineTooLong { max: self.max_line }
            } else {
                FrameError::Closed
            });
        }
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Ok(line)
    }
}

impl<R: Read, W: Write> Channel for TextChannel<R, W> {
    fn recv(&mut self) -> Result<Frame, FrameError> {
        let line = self.read_line()?;
        let mut parts = line.splitn(2, |byte| *byte == b' ');
        let name = parts.next().unwrap_or_default();
        let payload = parts
            .next()
            .ok_or(FrameError::Malformed("pas d'espace après le nom"))?;
        let kind =
            FrameType::from_name(name).ok_or(FrameError::Malformed("nom de message inconnu"))?;
        let payload = match kind {
            FrameType::Submit => submit_bytes(payload)?,
            _ => payload.to_vec(),
        };
        Ok(Frame { kind, payload })
    }

    fn send(&mut self, kind: FrameType, payload: &[u8]) -> io::Result<()> {
        let mut line = Vec::with_capacity(payload.len().saturating_add(16));
        line.extend_from_slice(kind.name().as_bytes());
        line.push(b' ');
        match kind {
            FrameType::Submit => {
                line.push(b'"');
                for byte in payload {
                    line.extend_from_slice(format!("{byte:02x}").as_bytes());
                }
                line.push(b'"');
            }
            _ => line.extend_from_slice(payload),
        }
        line.push(b'\n');
        self.writer.write_all(&line)?;
        self.writer.flush()
    }
}

/// Les octets du `.pbc` portés par la charge d'un `SUBMIT` : une chaîne JSON, deux chiffres hexadécimaux par octet,
/// dans l'une ou l'autre casse (K.2).
fn submit_bytes(payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    let hex: String = serde_json::from_slice(payload)
        .map_err(|_| FrameError::Malformed("la charge de SUBMIT n'est pas une chaîne JSON"))?;
    let digits = hex.as_bytes();
    if digits.len() % 2 != 0 {
        return Err(FrameError::Malformed(
            "SUBMIT : nombre impair de chiffres hexadécimaux",
        ));
    }
    digits
        .chunks_exact(2)
        .map(|pair| match pair {
            &[high, low] => Some(nibble(high)? << 4 | nibble(low)?),
            _ => None,
        })
        .collect::<Option<Vec<u8>>>()
        .ok_or(FrameError::Malformed(
            "SUBMIT : chiffre hexadécimal invalide",
        ))
}

/// La valeur d'un chiffre hexadécimal ASCII.
fn nibble(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}
