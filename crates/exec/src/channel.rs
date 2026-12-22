//! Le canal d'une connexion (D-017) : recevoir un message, en envoyer un. Le serveur ne connaît que ce trait ; le
//! cadrage binaire de K.2 est ici, le codage texte dans `text`.

use std::io::{self, Read, Write};

use crate::frame::{Frame, FrameError, FrameType, read_frame, write_frame};

/// Ce que la machine d'états de K.4 demande à son transport. Dans les deux codages, la charge utile est la même : du
/// JSON, ou les octets bruts du `.pbc` pour `SUBMIT`.
pub trait Channel {
    /// Le message suivant, déjà borné (K.2).
    fn recv(&mut self) -> Result<Frame, FrameError>;
    /// Envoie un message entier, puis vide le tampon.
    fn send(&mut self, kind: FrameType, payload: &[u8]) -> io::Result<()>;
}

/// Les trames binaires de K.2 sur un flux unique : une socket TCP, ou un flux en mémoire dans les tests.
pub struct BinaryChannel<S> {
    stream: S,
    /// La borne de `len` de ce qu'on reçoit : elle dépend du sens.
    max_len: u32,
}

impl<S: Read + Write> BinaryChannel<S> {
    pub fn new(stream: S, max_len: u32) -> BinaryChannel<S> {
        BinaryChannel { stream, max_len }
    }
}

impl<S: Read + Write> Channel for BinaryChannel<S> {
    fn recv(&mut self) -> Result<Frame, FrameError> {
        read_frame(&mut self.stream, self.max_len)
    }

    fn send(&mut self, kind: FrameType, payload: &[u8]) -> io::Result<()> {
        write_frame(&mut self.stream, kind, payload)
    }
}
