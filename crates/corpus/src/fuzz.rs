//! Fuzzing différentiel (D-020) : fabriquer des cas à partir d'une graine, notre machine servant d'oracle.
//!
//! `generate(graine, numéro)` rend un `Case` complet : un programme, ses exécutions, et pour chacune ce que **notre**
//! VM a demandé et rendu. `check_case` le rejoue ensuite contre n'importe quel `Backend`. Une divergence dit que les
//! deux machines diffèrent, pas laquelle a tort.

use std::num::NonZeroU16;

use arena::SplitMix64;
use pbc::{Fault, LoadError, Op, Operand, Program};
use vm::{Action, Env, MEM_SIZE, Machine, Memory, run_with};

use crate::case::{Answer, Call, Case, ExecCase, Expectation};
use crate::check::{Backend, CaseFailure, Reason, Replay, check_case};

/// Les valeurs où une machine pressée se trompe : le zéro des divisions, les décalages autour de 64, les bords de la
/// mémoire (B.1) et ceux de `i64`.
const LIMITS: [i64; 14] = [
    0,
    1,
    -1,
    2,
    63,
    64,
    65,
    255,
    256,
    i64::MAX,
    i64::MIN,
    i64::MIN + 1,
    -64,
    0x43,
];

/// Les mêmes, pour l'opérande d'un `PUSHI16`. `0x43` est l'octet de `JUMPDEST` : un saut peut y atterrir (A.3).
const SHORT_LIMITS: [i16; 12] = [0, 1, -1, 2, 63, 64, 65, 0x43, 255, 256, i16::MAX, i16::MIN];

/// Le budget d'une exécution qui n'en dit pas plus (`corpus/FORMAT.md`).
const USUAL_BUDGET: u16 = 1000;

/// Les tirages, tous issus d'un `SplitMix64` (D-010) : le même cas sort sur toute machine.
struct Dice(SplitMix64);

impl Dice {
    /// Un entier de `0..n`, ou 0 si `n` vaut 0.
    fn below(&mut self, n: u64) -> u64 {
        self.0.next_u64().checked_rem(n).unwrap_or(0)
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn byte(&mut self) -> u8 {
        self.0.next_u64().to_be_bytes()[0]
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        let index = usize::try_from(self.below(items.len() as u64)).ok()?;
        items.get(index).copied()
    }

    /// Une valeur de 64 bits : une limite, un petit entier, ou n'importe quoi.
    fn value(&mut self) -> i64 {
        match self.below(10) {
            0..=4 => self.pick(&LIMITS).unwrap_or(0),
            5..=7 => self.small(),
            _ => i64::from_be_bytes(self.0.next_u64().to_be_bytes()),
        }
    }

    /// Un entier de `-8..=8`.
    fn small(&mut self) -> i64 {
        i64::try_from(self.below(17)).unwrap_or(0) - 8
    }

    /// Un indice dans une table de `len` constantes : presque toujours valide, parfois le premier qui ne l'est plus
    /// (`BadConst`).
    fn index(&mut self, len: usize) -> u16 {
        let valid = self.below(len as u64);
        let index = if self.chance(98) { valid } else { len as u64 };
        u16::try_from(index).unwrap_or(0)
    }

    fn short(&mut self) -> i16 {
        match self.below(10) {
            0..=3 => self.pick(&SHORT_LIMITS).unwrap_or(0),
            4..=8 => i16::try_from(self.small()).unwrap_or(0),
            _ => i16::from_be_bytes([self.byte(), self.byte()]),
        }
    }
}

/// La fréquence d'un opcode dans un programme généré. Celles qui empilent et `JUMPDEST` sont favorisées : sans elles
/// la pile est vide et les sauts n'ont pas de cible. `HALT` et `RETURN` sont rares : ils arrêtent le programme.
///
/// Pas de bras `_` : un opcode ajouté en v2 ne compile pas tant qu'il n'a pas de fréquence ici.
fn weight(op: Op) -> u64 {
    match op {
        Op::Halt | Op::Return => 1,
        Op::PushI16 => 8,
        Op::JumpDest => 8,
        Op::Const | Op::Load | Op::Sense | Op::Trace => 4,
        Op::Dup | Op::Over | Op::Rand | Op::Store | Op::StoreX | Op::LoadX => 3,
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod | Op::Neg => 3,
        Op::Eq | Op::Lt | Op::Gt | Op::Not => 3,
        Op::And | Op::Or | Op::Xor | Op::Shl | Op::Shr | Op::BNot | Op::Sar => 3,
        Op::Jz | Op::Jnz | Op::Call => 3,
        Op::Drop | Op::Swap | Op::Rot | Op::ConstX | Op::Gas => 2,
        Op::Jmp | Op::JmpX | Op::CallX | Op::Act => 2,
    }
}

/// Un morceau de code. Les sauts attendent que tout soit posé pour connaître l'adresse de leur cible.
enum Piece {
    Bytes(Vec<u8>),
    /// `JMP`, `JZ`, `JNZ` ou `CALL` : l'opérande sera la distance jusqu'à une cible.
    Relative(Op),
    /// Un `PUSHI16` dont l'opérande sera l'adresse d'une cible, posé devant un `JMPX` ou un `CALLX`.
    PushTarget,
}

impl Piece {
    fn size(&self) -> usize {
        match self {
            Piece::Bytes(bytes) => bytes.len(),
            Piece::Relative(_) | Piece::PushTarget => 3,
        }
    }
}

fn push(value: i16) -> Piece {
    let [high, low] = value.to_be_bytes();
    Piece::Bytes(vec![Op::PushI16.byte(), high, low])
}

struct Generator {
    dice: Dice,
}

impl Generator {
    /// Le générateur du cas `index` de la graine `seed`. Chaque cas a son propre flux : on le retrouve sans rejouer
    /// les précédents. Le produit par un impair puis un tour de `SplitMix64` éparpillent des numéros voisins.
    fn new(seed: u64, index: u64) -> Generator {
        let mixed = seed ^ index.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let state = SplitMix64::new(mixed).next_u64();
        Generator {
            dice: Dice(SplitMix64::new(state)),
        }
    }

    fn program(&mut self) -> Result<Program, LoadError> {
        // Presque toujours quelques constantes : sans table, tout `CONST` faute.
        let count = if self.dice.chance(95) {
            1 + self.dice.below(4)
        } else {
            0
        };
        let constants: Vec<i64> = (0..count).map(|_| self.dice.value()).collect();
        let code = self.code(constants.len());
        Program::new(constants, code)
    }

    /// Un opcode, choisi selon `weight`. Presque toujours parmi ceux qui ont de quoi s'exécuter : assez de valeurs
    /// sur la pile (`height`), et pour `RETURN` un appel posé avant lui (`called`).
    fn op(&mut self, height: u8, called: bool) -> Op {
        let fed = self.dice.chance(97);
        let candidates: Vec<Op> = Op::ALL
            .into_iter()
            .filter(|&op| !fed || (op.stack_effect().0 <= height && (called || op != Op::Return)))
            .collect();
        let total: u64 = candidates.iter().map(|&op| weight(op)).sum();
        let mut ticket = self.dice.below(total);
        for &op in &candidates {
            if ticket < weight(op) {
                return op;
            }
            ticket -= weight(op);
        }
        Op::PushI16
    }

    /// Les morceaux d'une instruction : parfois un `PUSHI16` qui prépare ce qu'elle lit au sommet, puis elle-même.
    /// Rend aussi le nombre de valeurs ajoutées par cette préparation.
    fn instruction(&mut self, op: Op, constants: usize) -> (Vec<Piece>, u8) {
        let dice = &mut self.dice;
        let prepared = dice.chance(85);
        let before = match op {
            Op::Shl | Op::Shr | Op::Sar if prepared => {
                // Un décalage utile : de 0 à 70, ou négatif.
                Some(push(i16::try_from(dice.below(72)).unwrap_or(0) - 1))
            }
            Op::LoadX | Op::StoreX if prepared => {
                // Une adresse : presque toujours dans la mémoire, parfois juste dehors (B.1).
                let outside = if dice.chance(50) { 256 } else { -1 };
                Some(push(if dice.chance(95) {
                    i16::try_from(dice.below(256)).unwrap_or(0)
                } else {
                    outside
                }))
            }
            Op::ConstX if prepared => Some(push(i16::try_from(dice.index(constants)).unwrap_or(0))),
            // Un diviseur non nul une fois sur deux : sinon `DIV` et `MOD` ne font presque que fauter.
            Op::Div | Op::Mod if dice.chance(50) => {
                Some(push(dice.pick(&[1, -1, 2, 3, -3, 7, 64]).unwrap_or(1)))
            }
            Op::JmpX | Op::CallX if dice.chance(92) => Some(Piece::PushTarget),
            _ => None,
        };
        let piece = match op {
            Op::Jmp | Op::Jz | Op::Jnz | Op::Call => Piece::Relative(op),
            _ => Piece::Bytes(self.plain(op, constants)),
        };
        let added = u8::from(before.is_some());
        (before.into_iter().chain([piece]).collect(), added)
    }

    /// L'opcode et son opérande. La taille vient de `Op::operand` ; la valeur est le plus souvent valide.
    fn plain(&mut self, op: Op, constants: usize) -> Vec<u8> {
        let dice = &mut self.dice;
        let mut bytes = vec![op.byte()];
        match op.operand() {
            Operand::None => {}
            Operand::U8 => bytes.push(match op {
                // Les quatre actions de E.4, parfois une cinquième qui n'existe pas (`BadAction`).
                Op::Act if dice.chance(90) => dice.below(4).to_be_bytes()[7],
                Op::Sense if dice.chance(85) => dice.below(16).to_be_bytes()[7],
                Op::Load | Op::Store if dice.chance(70) => dice.below(8).to_be_bytes()[7],
                _ => dice.byte(),
            }),
            Operand::U16 => {
                bytes.extend_from_slice(&dice.index(constants).to_be_bytes());
            }
            Operand::I16 => bytes.extend_from_slice(&dice.short().to_be_bytes()),
        }
        bytes
    }

    fn code(&mut self, constants: usize) -> Vec<u8> {
        let mut pieces = Vec::new();
        // Une hauteur de pile sur laquelle on peut compter. Elle repart de zéro à chaque `JUMPDEST` : on y arrive par
        // un saut, donc sans savoir ce que la pile contient.
        let mut height: u8 = 0;
        let mut called = false;
        for _ in 0..4 + self.dice.below(60) {
            if self.dice.below(300) == 0 {
                // Un octet quelconque : presque toujours un opcode inconnu (B.2).
                pieces.push(Piece::Bytes(vec![self.dice.byte()]));
                continue;
            }
            let op = self.op(height, called);
            let (instruction, added) = self.instruction(op, constants);
            pieces.extend(instruction);
            let (pops, pushes) = op.stack_effect();
            height = height
                .saturating_add(added)
                .saturating_sub(pops)
                .saturating_add(pushes);
            called |= matches!(op, Op::Call | Op::CallX);
            if op == Op::JumpDest {
                height = 0;
            }
        }
        let halted = self.dice.chance(60);
        if halted {
            // Ce qui reste sur la pile ne figure pas dans le résultat (K.3) : quelques `TRACE` le rendent visible.
            for _ in 0..height.min(4) {
                pieces.push(Piece::Bytes(vec![Op::Trace.byte()]));
            }
            pieces.push(Piece::Bytes(vec![Op::Halt.byte()]));
        }
        let mut code = self.link(&pieces);
        // Parfois le code s'arrête un octet trop tôt : si c'était un opérande, l'instruction est coupée (`Truncated`).
        if !halted && code.len() > 1 && self.dice.chance(15) {
            code.pop();
        }
        code
    }

    /// Pose les morceaux bout à bout, puis donne à chaque saut une cible : le plus souvent un octet `JUMPDEST`, de
    /// préférence plus loin (un saut en arrière boucle jusqu'au bout du gaz), parfois n'importe quelle adresse.
    fn link(&mut self, pieces: &[Piece]) -> Vec<u8> {
        let mut code = Vec::new();
        let mut jumps = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Bytes(bytes) => code.extend_from_slice(bytes),
                Piece::Relative(op) => {
                    jumps.push((code.len(), true));
                    code.extend_from_slice(&[op.byte(), 0, 0]);
                }
                Piece::PushTarget => {
                    jumps.push((code.len(), false));
                    code.extend_from_slice(&[Op::PushI16.byte(), 0, 0]);
                }
            }
        }
        debug_assert_eq!(code.len(), pieces.iter().map(Piece::size).sum::<usize>());
        let marker = Op::JumpDest.byte();
        let landings: Vec<usize> = (0..code.len())
            .filter(|&at| code.get(at) == Some(&marker))
            .collect();
        for (at, relative) in jumps {
            let ahead: Vec<usize> = landings.iter().copied().filter(|&l| l > at).collect();
            let target = if self.dice.chance(2) {
                usize::try_from(self.dice.below(code.len() as u64 + 3)).unwrap_or(0)
            } else if self.dice.chance(75) && !ahead.is_empty() {
                self.dice.pick(&ahead).unwrap_or(0)
            } else {
                self.dice.pick(&landings).unwrap_or(0)
            };
            // Un saut relatif part de l'instruction suivante (B.3) ; `JMPX` et `CALLX` lisent une adresse.
            let operand = if relative {
                i64::try_from(target).unwrap_or(0) - i64::try_from(at + 3).unwrap_or(0)
            } else {
                i64::try_from(target).unwrap_or(0)
            };
            let [high, low] = i16::try_from(operand).unwrap_or(0).to_be_bytes();
            if let Some(slot) = code.get_mut(at + 1..at + 3) {
                slot.copy_from_slice(&[high, low]);
            }
        }
        code
    }

    /// Une mémoire initiale creuse : quelques cellules, souvent parmi les premières.
    fn memory(&mut self) -> Memory {
        let mut mem = [0; MEM_SIZE];
        for _ in 0..self.dice.below(5) {
            let bound = if self.dice.chance(60) { 8 } else { 256 };
            let cell = usize::try_from(self.dice.below(bound)).unwrap_or(0);
            if let Some(cell) = mem.get_mut(cell) {
                *cell = self.dice.value();
            }
        }
        mem
    }

    /// La première exécution tire ses réponses au fil des rappels. Les deux suivantes rejouent le même programme avec
    /// les mêmes réponses et un budget de `g` puis de `g − 1`, où `g` est le gaz consommé : la frontière de B.2.
    fn executions(&mut self, program: &Program) -> Vec<ExecCase> {
        let mem = self.memory();
        let budget = if self.dice.chance(60) {
            USUAL_BUDGET
        } else {
            u16::try_from(1 + self.dice.below(300)).unwrap_or(USUAL_BUDGET)
        };
        let budget = NonZeroU16::new(budget).unwrap_or(NonZeroU16::MIN);
        let mut oracle = Oracle {
            dice: &mut self.dice,
            calls: Vec::new(),
        };
        let expected = run_with(Machine::new(program, mem, budget), &mut oracle);
        let first = ExecCase {
            budget,
            mem,
            answers: answers_of(&oracle.calls),
            calls: oracle.calls,
            expected,
        };
        let used = first.expected.gas_used;
        let mut execs = Vec::new();
        if first.expected.fault != Some(Fault::OutOfGas) {
            for exact in [used, used.saturating_sub(1)] {
                if let Some(exact) = NonZeroU16::new(exact).filter(|&exact| exact != budget) {
                    execs.push(reference(program, &mem, exact, &first.answers));
                }
            }
        }
        execs.insert(0, first);
        execs
    }

    /// Abîme un fichier valide en un point de son en-tête ou de sa taille (A.1, A.2).
    fn damage(&mut self, bytes: &mut Vec<u8>) {
        let dice = &mut self.dice;
        let at = match dice.below(8) {
            // La magie, la version, les drapeaux, le nombre de constantes.
            0 => dice.below(4),
            1 => 4,
            2 => 5,
            3 => 6 + dice.below(2),
            // La longueur du code, rangée après les constantes ; souvent, ce sera une constante.
            4 => (bytes.len() as u64).saturating_sub(1 + dice.below(8)),
            5 => {
                bytes.push(dice.byte());
                return;
            }
            6 => {
                bytes.pop();
                return;
            }
            _ => {
                bytes.truncate(usize::try_from(dice.below(bytes.len() as u64)).unwrap_or(0));
                return;
            }
        };
        if let Some(byte) = bytes.get_mut(usize::try_from(at).unwrap_or(0)) {
            *byte ^= 1 << dice.below(8);
        }
    }
}

/// Répond aux rappels de l'exécution de référence en tirant chaque réponse, et les note.
struct Oracle<'d> {
    dice: &'d mut Dice,
    calls: Vec<Call>,
}

impl Env for Oracle<'_> {
    fn sense(&mut self, k: u8) -> Result<i64, Fault> {
        // K.3 : un `SENSED` porte une valeur ou une faute. `BadSensor` le plus souvent, parfois une autre.
        let answer = if !self.dice.chance(5) {
            Ok(self.dice.value())
        } else if self.dice.chance(75) {
            Err(Fault::BadSensor)
        } else {
            Err(self.dice.pick(&Fault::ALL).unwrap_or(Fault::BadSensor))
        };
        self.calls.push(Call::Sense { k, answer });
        answer
    }

    fn act(&mut self, action: Action) -> bool {
        let ok = self.dice.chance(50);
        self.calls.push(Call::Act { action, ok });
        ok
    }

    fn rand(&mut self) -> i64 {
        let value = self.dice.value();
        self.calls.push(Call::Rand { value });
        value
    }
}

/// Les réponses qu'un transcript a reçues, dans l'ordre : de quoi le rejouer.
fn answers_of(calls: &[Call]) -> Vec<Answer> {
    calls
        .iter()
        .map(|call| match *call {
            Call::Sense { answer: Ok(v), .. } => Answer::Sense(v),
            Call::Sense {
                answer: Err(fault), ..
            } => Answer::SenseFault(fault),
            Call::Act { ok, .. } => Answer::Act(ok),
            Call::Rand { value } => Answer::Rand(value),
        })
        .collect()
}

/// Ce que notre VM fait de `program` avec ces entrées : une exécution et son résultat attendu. Les réponses gardées
/// sont celles qui ont servi, une par rappel posé.
fn reference(program: &Program, mem: &Memory, budget: NonZeroU16, answers: &[Answer]) -> ExecCase {
    let mut replay = Replay::new(answers);
    let expected = run_with(Machine::new(program, *mem, budget), &mut replay);
    ExecCase {
        budget,
        mem: *mem,
        answers: answers_of(replay.transcript()),
        calls: replay.transcript().to_vec(),
        expected,
    }
}

/// Le cas numéro `index` de la graine `seed`. Un cas sur dix part d'un fichier abîmé : si notre chargeur le refuse,
/// le cas attend un refus ; sinon il s'exécute comme les autres.
///
/// L'erreur est celle de `Program::new` : elle ne se produit pas, le code généré fait de 1 à 250 octets environ.
pub fn generate(seed: u64, index: u64) -> Result<Case, LoadError> {
    let mut generator = Generator::new(seed, index);
    let mut program = generator.program()?;
    let mut bytes = program.to_bytes();
    let mut refused = None;
    if generator.dice.chance(10) {
        generator.damage(&mut bytes);
        match Program::load(&bytes) {
            Ok(loaded) => program = loaded,
            Err(error) => refused = Some(error),
        }
    }
    let origin = format!("generated by palestre fuzz --seed {seed} --first {index} --cases 1");
    let (clause, description, expectation) = match refused {
        Some(error) => (
            "A.2",
            format!("{origin}: the generating loader refuses this file"),
            Expectation::Refused {
                fault: error.fault_name().to_string(),
            },
        ),
        None => (
            "B.2",
            format!("{origin}: the expected result is what the generating machine does"),
            Expectation::Runs(generator.executions(&program)),
        ),
    };
    Ok(Case {
        name: format!("fuzz-s{seed}-{index:06}"),
        description,
        category: "fuzz".to_string(),
        clause: clause.to_string(),
        program: bytes,
        expectation,
    })
}

/// Ce qu'une réduction manipule : une seule exécution, encore sous forme modifiable.
#[derive(Clone)]
struct Candidate {
    constants: Vec<i64>,
    code: Vec<u8>,
    mem: Memory,
    budget: NonZeroU16,
    answers: Vec<Answer>,
}

impl Candidate {
    /// Le cas correspondant, son résultat attendu recalculé par notre VM. `None` si le code est vide.
    fn case(&self, model: &Case) -> Option<Case> {
        let program = Program::new(self.constants.clone(), self.code.clone()).ok()?;
        let exec = reference(&program, &self.mem, self.budget, &self.answers);
        Some(Case {
            description: format!("{} (reduced)", model.description),
            program: program.to_bytes(),
            expectation: Expectation::Runs(vec![exec]),
            ..model.clone()
        })
    }
}

/// Réduit un cas qui diverge : garde l'exécution fautive, puis retire des tranches du code, vide la table de
/// constantes et remet à zéro les cellules de la mémoire, tant que `backend` diverge encore sur le même champ (rappels, gaz, faute, action, trace ou
/// mémoire). Tout programme est légitime : après chaque retrait, notre VM recalcule simplement le résultat attendu.
///
/// Un désaccord sur le chargement, ou une erreur de transport, n'est pas réduit : le cas est rendu tel quel.
pub fn minimize(case: &Case, failure: &CaseFailure, backend: &mut dyn Backend) -> Case {
    let (Reason::Diverged(divergence), Some(index), Expectation::Runs(execs)) =
        (&failure.reason, failure.exec, &case.expectation)
    else {
        return case.clone();
    };
    let (Some(exec), Ok(program)) = (execs.get(index), Program::load(&case.program)) else {
        return case.clone();
    };
    let field = std::mem::discriminant(divergence);
    let mut diverges = |candidate: &Candidate| -> Option<Case> {
        let reduced = candidate.case(case)?;
        match check_case(&reduced, backend) {
            Err(CaseFailure {
                reason: Reason::Diverged(found),
                ..
            }) if std::mem::discriminant(&found) == field => Some(reduced),
            _ => None,
        }
    };

    let mut best = Candidate {
        constants: program.constants().to_vec(),
        code: program.code().to_vec(),
        mem: exec.mem,
        budget: exec.budget,
        answers: exec.answers.clone(),
    };
    // Isoler l'exécution peut suffire à faire disparaître la divergence, si elle tenait à une exécution précédente
    // (K.9 dit qu'elles sont indépendantes). On garde alors le cas entier.
    let Some(mut reduced) = diverges(&best) else {
        return case.clone();
    };
    let mut progress = true;
    while progress {
        progress = false;
        // Des tranches de plus en plus courtes : une boucle et son saut partent ensemble, là où retirer un seul octet
        // décalerait la cible du saut et ferait disparaître la divergence.
        let mut width = best.code.len().div_ceil(2);
        while width >= 1 {
            let mut at = 0;
            while at + width <= best.code.len() {
                let mut shorter = best.clone();
                shorter.code.drain(at..at + width);
                match diverges(&shorter) {
                    Some(case) => (best, reduced, progress) = (shorter, case, true),
                    None => at += 1,
                }
            }
            width /= 2;
        }
        // Une table de constantes dont le programme réduit ne se sert plus.
        if !best.constants.is_empty() {
            let mut bare = best.clone();
            bare.constants.clear();
            if let Some(case) = diverges(&bare) {
                (best, reduced, progress) = (bare, case, true);
            }
        }
        for cell in 0..MEM_SIZE {
            if best.mem.get(cell).is_none_or(|&value| value == 0) {
                continue;
            }
            let mut emptier = best.clone();
            if let Some(value) = emptier.mem.get_mut(cell) {
                *value = 0;
            }
            if let Some(case) = diverges(&emptier) {
                (best, reduced, progress) = (emptier, case, true);
            }
        }
    }
    reduced
}
