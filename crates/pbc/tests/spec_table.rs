#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Notre table d'opcodes comparée à celle de la spécification elle-même : la table de B.3 est lue dans
//! `SPEC-PBC-v1.md`, ligne par ligne. Le jour où le sujet change (un opcode ajouté, un coût de gaz modifié), il
//! suffit de récupérer le nouveau fichier : ce test dit ce qui ne correspond plus, avant tout cas de corpus.

use pbc::{Op, Operand};

const SPEC: &str = include_str!("../../../SPEC-PBC-v1.md");

#[derive(Debug)]
struct Row {
    byte: u8,
    mnemonic: String,
    operand: Operand,
    gas: u16,
    /// (valeurs dépilées, valeurs empilées), comptées dans la colonne « Pile ».
    stack: (u8, u8),
}

/// Les lignes de la table de B.3 : celles qui suivent l'en-tête `| Code | Mnémonique | Opérande | Gaz | Pile | …`.
fn spec_rows() -> Vec<Row> {
    let mut lines = SPEC
        .lines()
        .skip_while(|line| !(line.starts_with("| Code") && line.contains("Mnémonique")));
    assert!(
        lines.next().is_some(),
        "table de B.3 introuvable dans la spec"
    );
    assert!(lines.next().is_some(), "ligne de séparation attendue");
    lines
        .take_while(|line| line.starts_with('|'))
        .map(row)
        .collect()
}

fn row(line: &str) -> Row {
    // Un `|` écrit dans une cellule est échappé (`0\|1`) : il ne sépare pas deux colonnes.
    let line = line.replace("\\|", "/");
    let cells: Vec<&str> = line
        .split('|')
        .map(|cell| cell.trim().trim_matches('`'))
        .collect();
    let [_, code, mnemonic, operand, gas, stack, ..] = cells.as_slice() else {
        panic!("ligne de B.3 inattendue : {line}")
    };
    let byte = u8::from_str_radix(code.trim_start_matches("0x"), 16)
        .unwrap_or_else(|_| panic!("code illisible : {line}"));
    let operand = match *operand {
        "—" => Operand::None,
        "u8" => Operand::U8,
        "u16" => Operand::U16,
        "i16" => Operand::I16,
        other => panic!("opérande inconnu de nous, `{other}` : {line}"),
    };
    let (before, after) = stack
        .split_once("--")
        .unwrap_or_else(|| panic!("colonne Pile sans `--` : {line}"));
    let count = |side: &str| u8::try_from(side.split_whitespace().count()).unwrap();
    Row {
        byte,
        // `CONST k` : le mnémonique est le premier mot, le reste nomme l'opérande.
        mnemonic: mnemonic.split_whitespace().next().unwrap().to_string(),
        operand,
        gas: gas
            .parse()
            .unwrap_or_else(|_| panic!("gaz illisible : {line}")),
        stack: (count(before), count(after)),
    }
}

#[test]
fn our_opcode_table_is_the_one_the_spec_prints() {
    let rows = spec_rows();
    for row in &rows {
        let op = Op::from_byte(row.byte)
            .unwrap_or_else(|| panic!("la spec a un opcode que nous n'avons pas : {row:?}"));
        assert_eq!(op.operand(), row.operand, "opérande de {row:?}");
        assert_eq!(op.gas(), row.gas, "gaz de {row:?}");
        assert_eq!(op.stack_effect(), row.stack, "effet sur la pile de {row:?}");
        // Indicatif selon B.3, mais c'est ce que lit notre assembleur.
        assert_eq!(op.mnemonic(), row.mnemonic, "mnémonique de {row:?}");
    }
    // Et rien de plus chez nous : ni dans la liste, ni parmi les 256 octets.
    assert_eq!(Op::ALL.len(), rows.len());
    for op in Op::ALL {
        assert!(
            rows.iter().any(|row| row.byte == op.byte()),
            "{op:?} n'est pas dans la spec"
        );
    }
    for byte in 0..=255u8 {
        assert_eq!(
            Op::from_byte(byte).is_some(),
            rows.iter().any(|row| row.byte == byte),
            "octet {byte:#04x}"
        );
    }
}

#[test]
fn the_spec_table_is_read_whole() {
    // Garde-fou du lecteur lui-même : s'il s'arrêtait trop tôt, le test au-dessus passerait à tort.
    let rows = spec_rows();
    assert_eq!(rows.first().map(|row| row.byte), Some(0x00));
    assert_eq!(rows.last().map(|row| row.byte), Some(0xF0));
    assert!(rows.len() >= 43);
}
