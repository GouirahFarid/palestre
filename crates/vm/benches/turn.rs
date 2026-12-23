#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Le temps d'un tour (D-022). Quatre charges : deux boucles qui consomment tout le gaz et mesurent la répartition
//! des instructions, un tour du récolteur avec ses rappels, et un tour presque vide qui mesure ce qu'on paie avant la
//! première instruction. Plus le chargement d'un programme : ce qu'on calcule d'avance se paie là.
//!
//! `cargo bench -p vm` ; `cargo bench -p vm -- --save-baseline avant` puis `-- --baseline avant` pour comparer.

use std::hint::black_box;
use std::num::NonZeroU16;

use criterion::{Criterion, criterion_group, criterion_main};
use pbc::{Fault, Program};
use vm::{Action, Env, MEM_SIZE, Machine, run_with};

/// Une boucle de calcul sans fin : elle s'arrête quand le gaz manque.
const COMPUTE: &str = "
    PUSHI16 0
boucle:
    JUMPDEST
    PUSHI16 1
    ADD
    DUP
    PUSHI16 3
    MUL
    DROP
    JMP boucle
";

/// La même, en lectures et écritures de la mémoire.
const MEMORY: &str = "
boucle:
    JUMPDEST
    LOAD 0
    PUSHI16 1
    ADD
    STORE 0
    LOAD 1
    LOAD 0
    XOR
    STORE 1
    JMP boucle
";

/// Une boucle qui trace à chaque passage : 13 107 valeurs avec tout le gaz. C'est la charge qui a besoin de la trace.
const TRACE: &str = "
boucle:
    JUMPDEST
    PUSHI16 7
    TRACE
    JMP boucle
";

/// Un monde figé : chaque capteur a sa valeur, toute action réussit, `RAND` rend toujours 0.
struct World {
    sensors: [i64; 16],
}

impl Env for World {
    fn sense(&mut self, k: u8) -> Result<i64, Fault> {
        self.sensors
            .get(usize::from(k))
            .copied()
            .ok_or(Fault::BadSensor)
    }
    fn act(&mut self, _action: Action) -> bool {
        true
    }
    fn rand(&mut self) -> i64 {
        0
    }
}

fn turn(program: &Program, budget: u16, world: &mut World) -> u16 {
    let machine = Machine::new(program, [0; MEM_SIZE], NonZeroU16::new(budget).unwrap());
    run_with(black_box(machine), world).gas_used
}

fn benches(c: &mut Criterion) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let read = |path: &str| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    let compute = asm::assemble(COMPUTE).unwrap();
    let memory = asm::assemble(MEMORY).unwrap();
    let trace = asm::assemble(TRACE).unwrap();
    let harvester = asm::assemble(&read("agents/harvester.asm")).unwrap();
    let idler = asm::assemble(&read("agents/idler.asm")).unwrap();

    // Le plus long chemin du récolteur : rien à manger ni à ramasser, la case devant lui est bloquée, il tire un cap.
    let mut blocked = World { sensors: [0; 16] };
    blocked.sensors[2] = 100;
    blocked.sensors[8] = 1;
    let mut empty = World { sensors: [0; 16] };

    // Chaque charge fait ce qu'on croit : les boucles vont au bout du gaz, le récolteur se déplace sans faute.
    assert_eq!(turn(&compute, u16::MAX, &mut empty), u16::MAX - 1);
    assert_eq!(turn(&harvester, 1000, &mut blocked), 213);
    assert_eq!(turn(&idler, 1000, &mut empty), 0);

    let bytes = harvester.to_bytes();
    c.bench_function("chargement du recolteur", |b| {
        b.iter(|| Program::load(black_box(&bytes)).unwrap())
    });
    // Le plus gros programme que A.1 autorise : ce qu'un `SUBMIT` peut coûter au serveur.
    let largest = Program::new(Vec::new(), vec![0x02; pbc::MAX_CODE_LEN])
        .unwrap()
        .to_bytes();
    c.bench_function("chargement de 65535 octets de code", |b| {
        b.iter(|| Program::load(black_box(&largest)).unwrap())
    });
    c.bench_function("calcul, 65535 de gaz", |b| {
        b.iter(|| turn(&compute, u16::MAX, &mut empty))
    });
    c.bench_function("memoire, 65535 de gaz", |b| {
        b.iter(|| turn(&memory, u16::MAX, &mut empty))
    });
    c.bench_function("trace, 65535 de gaz", |b| {
        b.iter(|| turn(&trace, u16::MAX, &mut empty))
    });
    c.bench_function("recolteur, un tour (budget 1000)", |b| {
        b.iter(|| turn(&harvester, 1000, &mut blocked))
    });
    c.bench_function("inerte, un tour (budget 1000)", |b| {
        b.iter(|| turn(&idler, 1000, &mut empty))
    });
    c.bench_function("inerte, un tour (budget 65535)", |b| {
        b.iter(|| turn(&idler, u16::MAX, &mut empty))
    });
}

criterion_group!(group, benches);
criterion_main!(group);
