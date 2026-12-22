#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! La preuve de D-019 : chaque programme est compilé deux fois, sans puis avec les optimisations, et exécuté deux
//! fois dans le même monde. Les deux exécutions doivent poser les mêmes rappels dans le même ordre, tracer les mêmes
//! valeurs, finir par la même faute, laisser les mêmes cellules `0..=127`, et l'optimisée ne jamais coûter plus.

use std::collections::VecDeque;
use std::num::NonZeroU16;

use pbc::Fault;
use proptest::prelude::*;
use proptest::sample::select;
use vm::{Action, Env, Machine, Memory, Report, run_with};

/// Un monde écrit d'avance. Un capteur répond selon son numéro, pas selon l'ordre des questions : deux programmes
/// qui poseraient les mêmes questions dans un ordre différent recevraient les mêmes réponses, et c'est le journal
/// des rappels qui trahirait l'écart.
#[derive(Clone, Default)]
struct World {
    sensors: [i64; 16],
    act: bool,
    rands: VecDeque<i64>,
    log: Vec<String>,
}

impl Env for World {
    fn sense(&mut self, k: u8) -> Result<i64, Fault> {
        self.log.push(format!("SENSE {k}"));
        self.sensors
            .get(usize::from(k))
            .copied()
            .ok_or(Fault::BadSensor)
    }
    fn act(&mut self, action: Action) -> bool {
        self.log
            .push(format!("ACT {} {}", action.kind.name(), action.arg));
        self.act
    }
    fn rand(&mut self) -> i64 {
        self.log.push("RAND".to_string());
        let value = self.rands.pop_front().unwrap_or(0);
        self.rands.push_back(value);
        value
    }
}

fn run(program: &pbc::Program, mem: Memory, world: &World) -> (Report, Vec<String>) {
    let mut world = world.clone();
    let budget = NonZeroU16::new(u16::MAX).unwrap();
    let report = run_with(Machine::new(program, mem, budget), &mut world);
    (report, world.log)
}

/// Les cellules de l'agent. Celles du compilateur, `128..=255`, ne sont pas comparées : un paramètre remplacé n'y est
/// plus rangé, et un programme `agon` ne peut les lire que par une adresse calculée qui sort de `0..=127`.
fn agent_cells(mem: &Memory) -> &[i64] {
    &mem[..128]
}

/// Compare les deux compilations de `source` dans `world`. Rend `(gaz de la référence, gaz de l'optimisée)`, ou `None`
/// quand la référence finit en `OutOfGas` ou en `StackOverflow` : l'optimisée consomme moins de gaz et moins de pile,
/// elle peut alors aller plus loin, et les deux ne sont pas comparables.
fn compare(source: &str, mem: Memory, world: &World) -> Option<(u16, u16)> {
    let reference = agon::compile(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let optimized =
        agon::compile_optimized(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let asm = || agon::compile_to_asm_optimized(source).unwrap();
    // Le vérificateur statique (D-014) refuse certains programmes tirés au hasard, par exemple un `act` dans une
    // boucle, qu'il voit comme un second `ACT` possible. Ce qu'on demande : un programme qu'il acceptait reste accepté.
    if verify::verify(&reference).is_safe() {
        assert!(verify::verify(&optimized).is_safe(), "{source}\n{}", asm());
    }

    let (expected, expected_log) = run(&reference, mem, world);
    if matches!(expected.fault, Some(Fault::OutOfGas | Fault::StackOverflow)) {
        return None;
    }
    let (actual, actual_log) = run(&optimized, mem, world);
    assert_eq!(actual_log, expected_log, "rappels\n{source}\n{}", asm());
    assert_eq!(actual.trace, expected.trace, "trace\n{source}\n{}", asm());
    assert_eq!(actual.fault, expected.fault, "faute\n{source}\n{}", asm());
    assert_eq!(actual.act, expected.act, "action\n{source}\n{}", asm());
    assert_eq!(
        agent_cells(&actual.mem),
        agent_cells(&expected.mem),
        "mémoire\n{source}\n{}",
        asm()
    );
    assert!(
        actual.gas_used <= expected.gas_used,
        "gaz : {} > {}\n{source}\n{}",
        actual.gas_used,
        expected.gas_used,
        asm()
    );
    Some((expected.gas_used, actual.gas_used))
}

/// Un monde où le capteur `k` répond `sensors[k]`, et les autres 0.
fn world(sensors: &[i64]) -> World {
    let mut world = World {
        act: true,
        ..World::default()
    };
    for (cell, value) in world.sensors.iter_mut().zip(sensors) {
        *cell = *value;
    }
    world
}

/// Les mnémoniques du texte optimisé, sans opérandes, étiquettes ni commentaires.
fn mnemonics(source: &str) -> Vec<String> {
    agon::compile_to_asm_optimized(source)
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("    "))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect()
}

fn count(source: &str, mnemonic: &str) -> usize {
    mnemonics(source).iter().filter(|m| *m == mnemonic).count()
}

// --- Les quatre optimisations, une par une ---------------------------------------------------------------------

#[test]
fn constant_subexpressions_become_literals() {
    let source = "const K = 3; fn main() { trace(2 + K * 4); trace(sense(0) + (10 - 4)); }";
    assert_eq!(count(source, "MUL"), 0);
    // Il reste une seule addition : celle dont un opérande vient du monde.
    assert_eq!(count(source, "ADD"), 1);
    assert_eq!(count(source, "SUB"), 0);
    let (before, after) = compare(source, [0; 256], &world(&[5])).unwrap();
    assert!(after < before);
}

#[test]
fn a_division_by_zero_is_not_folded_and_still_faults() {
    let source = "fn main() { trace(1); trace(7 / (2 - 2)); trace(2); }";
    assert_eq!(count(source, "DIV"), 1);
    compare(source, [0; 256], &world(&[])).unwrap();
    let (report, _) = run(
        &agon::compile_optimized(source).unwrap(),
        [0; 256],
        &world(&[]),
    );
    assert_eq!(
        (report.fault, report.trace),
        (Some(Fault::DivByZero), vec![1])
    );
}

#[test]
fn conditions_jump_on_the_compared_value() {
    // Chaque forme de condition, des deux côtés du zéro. Aucune ne calcule plus son 0 ou 1 avec `NOT`.
    let conditions = [
        "x != 0",
        "0 != x",
        "x == 0",
        "0 == x",
        "!x",
        "x != y",
        "x <= y",
        "x >= y",
        "x < y",
        "x > y",
        "x == y",
        "x",
        "x & 1",
        "!(x == y)",
    ];
    for cond in conditions {
        let source = format!(
            "fn main() {{ let x = sense(0); let y = sense(1); \
             if {cond} {{ trace(1); }} else {{ trace(2); }} \
             let n = 3; while {cond} {{ trace(n); n = n - 1; if n == 0 {{ return; }} }} trace(9); }}"
        );
        for x in [-2, 0, 1, 5] {
            for y in [-2, 0, 1, 5] {
                compare(&source, [0; 256], &world(&[x, y])).unwrap();
            }
        }
    }
    let source =
        "fn main() { let x = sense(0); if x != 0 { trace(1); } while x <= 3 { x = x + 1; } }";
    assert_eq!(count(source, "NOT"), 0);
    assert_eq!(count(source, "EQ"), 0);
    assert_eq!(count(source, "JNZ"), 1);
}

#[test]
fn a_small_function_is_copied_at_each_call_and_no_longer_emitted() {
    let source = "fn bit(mask, d) { return (mask >>> d) & 1; } \
                  fn main() { let m = sense(0); let d = 0; while d != 4 { trace(bit(m, d)); d = d + 1; } }";
    assert_eq!(count(source, "CALL"), 0);
    assert_eq!(count(source, "RETURN"), 0);
    // Deux variables de l'appelant : elles remplacent les paramètres, rien n'est rangé pour l'appel.
    assert_eq!(count(source, "STORE"), 3);
    let (before, after) = compare(source, [0; 256], &world(&[0b1010])).unwrap();
    assert!(after < before);
}

#[test]
fn an_argument_that_asks_the_world_is_asked_once_and_in_order() {
    // Le paramètre est lu deux fois : la question n'est posée qu'une fois.
    let twice = "fn twice(x) { return x + x; } fn main() { trace(twice(sense(1))); }";
    compare(twice, [0; 256], &world(&[0, 21])).unwrap();
    let (report, log) = run(
        &agon::compile_optimized(twice).unwrap(),
        [0; 256],
        &world(&[0, 21]),
    );
    assert_eq!((report.trace, log), (vec![42], vec!["SENSE 1".to_string()]));

    // Le corps lit `b` avant `a` : les arguments sont quand même calculés dans l'ordre de l'appel.
    let swapped = "fn sub(a, b) { return b - a; } fn main() { trace(sub(sense(1), rand())); }";
    compare(swapped, [0; 256], &world(&[0, 4])).unwrap();
    let (_, log) = run(
        &agon::compile_optimized(swapped).unwrap(),
        [0; 256],
        &world(&[0, 4]),
    );
    assert_eq!(log, ["SENSE 1", "RAND"]);

    // Un paramètre que le corps n'utilise pas : son argument est calculé quand même.
    let unused = "fn first(a, b) { return a; } fn main() { trace(first(7, sense(3))); }";
    compare(unused, [0; 256], &world(&[])).unwrap();
    let (_, log) = run(
        &agon::compile_optimized(unused).unwrap(),
        [0; 256],
        &world(&[]),
    );
    assert_eq!(log, ["SENSE 3"]);
}

#[test]
fn a_fault_in_a_copied_body_comes_after_every_argument() {
    // Sans optimisation, les deux arguments sont calculés avant que le corps ne divise par zéro : le tirage a lieu.
    let source = "fn ratio(a, b) { return (10 / a) + b; } fn main() { trace(ratio(sense(0), rand())); trace(1); }";
    compare(source, [0; 256], &world(&[0])).unwrap();
    let (report, log) = run(
        &agon::compile_optimized(source).unwrap(),
        [0; 256],
        &world(&[0]),
    );
    assert_eq!(report.fault, Some(Fault::DivByZero));
    assert_eq!(log, ["SENSE 0", "RAND"]);
    // Même chose quand le diviseur est une constante, donc remplacée dans le corps.
    let source = "fn ratio(a, b) { return (10 / a) + b; } fn main() { trace(ratio(0, rand())); }";
    compare(source, [0; 256], &world(&[])).unwrap();
}

#[test]
fn nested_copies_use_the_same_cells_as_nested_calls() {
    let source = "fn bit(mask, d) { return (mask >>> d) & 1; } \
                  fn main() { trace(bit(sense(0), bit(sense(1), rand()))); trace(bit(bit(sense(2), 1) + 6, sense(3))); }";
    for sensors in [[0, 0, 0, 0], [6, 5, 2, 1], [-1, -1, -1, 2], [3, 2, 7, 0]] {
        let mut world = world(&sensors);
        world.rands = VecDeque::from([1, 0, 2]);
        compare(source, [0; 256], &world).unwrap();
    }
}

#[test]
fn functions_that_are_not_one_expression_are_still_called() {
    // Deux instructions, ou un appel à une autre fonction du programme : l'appel reste un `CALL`.
    let two_statements =
        "fn f(a) { let t = a + 1; return t * 2; } fn main() { trace(f(sense(0))); }";
    assert_eq!(count(two_statements, "CALL"), 1);
    compare(two_statements, [0; 256], &world(&[4])).unwrap();

    let caller =
        "fn g(a) { return a + 1; } fn f(a) { return g(a) * 2; } fn main() { trace(f(sense(0))); }";
    // `g` est recopiée dans `f` ; `f` appelle une fonction du programme, elle reste une vraie fonction.
    assert_eq!(count(caller, "CALL"), 1);
    compare(caller, [0; 256], &world(&[4])).unwrap();
}

#[test]
fn main_runs_without_a_call_frame() {
    let source = "fn main() { trace(1); if sense(0) != 0 { return sense(1); } trace(2); }";
    assert_eq!(count(source, "CALL"), 0);
    assert_eq!(count(source, "RETURN"), 0);
    // Le `return sense(1);` de `main` pose encore sa question, même si sa valeur ne va nulle part.
    for x in [0, 1] {
        let (before, after) = compare(source, [0; 256], &world(&[x, 9])).unwrap();
        assert!(after < before);
    }
    let (_, log) = run(
        &agon::compile_optimized(source).unwrap(),
        [0; 256],
        &world(&[1, 9]),
    );
    assert_eq!(log, ["SENSE 0", "SENSE 1"]);
}

#[test]
fn without_the_option_the_output_is_the_one_of_d016() {
    // La référence ne doit pas bouger : c'est contre elle que tout le reste est comparé.
    let source = "fn bit(m, d) { return (m >>> d) & 1; } fn main() { if bit(sense(0), 2) != 0 { trace(1 + 2); } }";
    let asm = agon::compile_to_asm(source).unwrap();
    let instructions: Vec<&str> = asm
        .lines()
        .filter(|line| line.starts_with("    "))
        .filter_map(|line| line.split(';').next().map(str::trim))
        .collect();
    assert_eq!(&instructions[..2], ["CALL fn_main", "HALT"]);
    assert!(instructions.contains(&"CALL fn_bit"));
    assert!(
        instructions
            .windows(4)
            .any(|w| w == ["PUSHI16 0", "EQ", "NOT", "JZ L0"])
    );
    assert!(
        instructions
            .windows(3)
            .any(|w| w == ["PUSHI16 1", "PUSHI16 2", "ADD"])
    );
}

// --- Les agents du dépôt -----------------------------------------------------------------------------------------

#[test]
fn the_repository_agents_behave_the_same_and_cost_less() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../agents");
    for name in ["harvester", "hoarder", "sweeper"] {
        let source = std::fs::read_to_string(format!("{root}/{name}.agon")).unwrap();
        let (mut runs, mut saved) = (0u32, 0u32);
        // Les capteurs que lisent ces agents (E.3) : énergie, porté, case, bords, ressources, voisins.
        for energy in [3, 18, 40, 100] {
            for carried in [0, 2] {
                for here in [0, 3] {
                    for blocked in [0, 5, 10, 15] {
                        for resources in [0, 4, 10] {
                            for agents in [0, 2] {
                                for (rand, heading) in [(0, 0), (3, 2), (6, 1)] {
                                    let mut sensors = [0; 14];
                                    sensors[2] = energy;
                                    sensors[3] = carried;
                                    sensors[4] = here;
                                    sensors[8] = blocked;
                                    sensors[9] = resources;
                                    sensors[13] = agents;
                                    let mut world = world(&sensors);
                                    world.rands = VecDeque::from([rand]);
                                    // Les cellules où ces agents gardent leur cap d'un tour à l'autre.
                                    let mut mem = [0; 256];
                                    mem[0] = heading;
                                    mem[1] = heading & 1;
                                    mem[3] = heading;
                                    let (before, after) = compare(&source, mem, &world).unwrap();
                                    assert!(after < before, "{name} : {after} >= {before}");
                                    runs += 1;
                                    saved += u32::from(before - after);
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(runs, 1152);
        // `main` sans cadre fait gagner 12 de gaz à chaque tour, au moins.
        assert!(
            saved >= 12 * runs,
            "{name} : {saved} de gaz gagnés sur {runs} tours"
        );
    }
}

#[test]
fn whole_matches_are_the_same_turn_for_turn() {
    // Au-delà d'un tour : chaque paire d'agents du dépôt, des deux côtés, joue le même match avec les deux
    // compilations. Les journaux ne diffèrent que par le gaz, qui ne monte jamais.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let read = |path: &str| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    let sources =
        ["harvester", "hoarder", "sweeper"].map(|name| read(&format!("agents/{name}.agon")));
    let reference = sources
        .each_ref()
        .map(|source| agon::compile(source).unwrap());
    let optimized = sources
        .each_ref()
        .map(|source| agon::compile_optimized(source).unwrap());
    let map = arena::Map::parse(&read("maps/default.map")).unwrap();
    let mut turns = 0;
    for seed in 0..3 {
        let config = arena::Config {
            seed,
            ..arena::Config::default()
        };
        for a in 0..3 {
            for b in 0..3 {
                let mut expected = arena::play([&reference[a], &reference[b]], &map, &config);
                let mut actual = arena::play([&optimized[a], &optimized[b]], &map, &config);
                assert_eq!(
                    actual.turns.len(),
                    expected.turns.len(),
                    "{a} contre {b}, graine {seed}"
                );
                for (after, before) in actual.turns.iter_mut().zip(&mut expected.turns) {
                    for (after, before) in after.agents.iter_mut().zip(&mut before.agents) {
                        assert!(after.gas_used < before.gas_used);
                        (after.gas_used, before.gas_used) = (0, 0);
                        turns += 1;
                    }
                }
                assert_eq!(actual, expected, "{a} contre {b}, graine {seed}");
            }
        }
    }
    assert!(turns > 1000, "{turns} tours comparés");
}

// --- Des programmes tirés au hasard ------------------------------------------------------------------------------

const OPERATORS: [&str; 17] = [
    "+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&", "|", "^", "<<", ">>", ">>>",
];

/// Une expression sur les variables `vars`. `calls` : peut-elle appeler les fonctions `f`, `g`, `h`, `k` du programme
/// tiré ? (Non dans le corps de `f` et de `g`, qui doivent rester des feuilles pour être recopiées.)
fn expr(vars: &'static [&'static str], calls: bool) -> BoxedStrategy<String> {
    let leaf = prop_oneof![
        3 => (-3i64..10).prop_map(|n| n.to_string()),
        1 => Just("100000".to_string()),
        1 => Just("K".to_string()),
        4 => select(vars.to_vec()).prop_map(str::to_string),
        2 => (0u8..4).prop_map(|k| format!("sense({k})")),
        1 => Just("rand()".to_string()),
        2 => (0u8..4).prop_map(|k| format!("mem[{k}]")),
    ];
    leaf.prop_recursive(3, 24, 3, move |inner| {
        let binary = (inner.clone(), select(OPERATORS.to_vec()), inner.clone())
            .prop_map(|(a, op, b)| format!("({a} {op} {b})"));
        let unary =
            (select(vec!["-", "!", "~"]), inner.clone()).prop_map(|(op, a)| format!("({op}{a})"));
        // Une adresse calculée, ramenée dans les cellules de l'agent.
        let load = inner.clone().prop_map(|a| format!("mem[{a} & 3]"));
        if calls {
            let call = prop_oneof![
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("f({a}, {b})")),
                inner.clone().prop_map(|a| format!("g({a})")),
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("h({a}, {b})")),
                inner.clone().prop_map(|a| format!("k({a})")),
            ];
            prop_oneof![4 => binary, 1 => unary, 1 => load, 3 => call].boxed()
        } else {
            prop_oneof![4 => binary, 1 => unary, 1 => load].boxed()
        }
    })
    .boxed()
}

/// Une condition : une expression quelconque, ou l'une des formes que l'optimiseur reconnaît.
fn condition() -> BoxedStrategy<String> {
    let e = || expr(&["x", "y"], true);
    prop_oneof![
        e(),
        e().prop_map(|a| format!("{a} != 0")),
        e().prop_map(|a| format!("0 == {a}")),
        e().prop_map(|a| format!("!{a}")),
        (e(), select(vec!["!=", "<=", ">=", "<", "=="]), e())
            .prop_map(|(a, op, b)| format!("{a} {op} {b}")),
    ]
    .boxed()
}

/// Une instruction de `main`, sans boucle : les boucles sont ajoutées autour, avec un compteur que rien d'autre ne
/// modifie, pour que tout programme tiré termine.
fn statement() -> BoxedStrategy<String> {
    let e = || expr(&["x", "y"], true);
    let simple = prop_oneof![
        3 => e().prop_map(|a| format!("x = {a};")),
        3 => e().prop_map(|a| format!("y = {a};")),
        3 => e().prop_map(|a| format!("trace({a});")),
        2 => ((0u8..4), e()).prop_map(|(k, a)| format!("mem[{k}] = {a};")),
        2 => (e(), e()).prop_map(|(k, a)| format!("mem[{k} & 3] = {a};")),
        1 => e().prop_map(|a| format!("{a};")),
        1 => ((0u8..4), e()).prop_map(|(k, a)| format!("act({k}, {a});")),
        1 => e().prop_map(|a| format!("return {a};")),
        1 => Just("return;".to_string()),
        1 => Just("halt;".to_string()),
    ];
    simple
        .prop_recursive(2, 12, 3, |inner| {
            let block =
                || prop::collection::vec(inner.clone(), 0..3).prop_map(|stmts| stmts.join(" "));
            prop_oneof![
                (condition(), block()).prop_map(|(c, then)| format!("if {c} {{ {then} }}")),
                (condition(), block(), block())
                    .prop_map(|(c, then, other)| format!("if {c} {{ {then} }} else {{ {other} }}")),
            ]
        })
        .boxed()
}

fn program() -> impl Strategy<Value = String> {
    let body = || prop::collection::vec(statement(), 0..4).prop_map(|stmts| stmts.join(" "));
    (
        // `f` et `g` sont des feuilles d'une seule expression : recopiées. `h` a deux instructions et `k` appelle
        // `f` : elles restent de vraies fonctions.
        expr(&["a", "b"], false),
        expr(&["a"], false),
        expr(&["a", "b"], false),
        expr(&["a"], false),
        // Les valeurs de départ de `x` et de `y` : aucune variable n'existe encore.
        (expr(&["K"], true), expr(&["K"], true)),
        (body(), body(), body()),
        (1u8..4, condition()),
    )
        .prop_map(
            |(f, g, h, k, (x, y), (first, looped, last), (turns, cond))| {
                format!(
                    "const K = 3 * 7 - 1;\n\
                 fn f(a, b) {{ return {f}; }}\n\
                 fn g(a) {{ return {g}; }}\n\
                 fn h(a, b) {{ let t = {h}; return t + a; }}\n\
                 fn k(a) {{ return f(a, {k}) + 1; }}\n\
                 fn main() {{\n\
                     let x = {x}; let y = {y};\n\
                     {first}\n\
                     let i = {turns}; while i != 0 {{ {looped} i = i - 1; }}\n\
                     let j = 2; while {cond} {{ j = j - 1; if j <= 0 {{ halt; }} }}\n\
                     {last}\n\
                 }}\n"
                )
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Aucun programme tiré n'appelle `gas()` : un programme qui lit son propre coût n'a pas à se comporter de la même
    /// façon une fois optimisé.
    #[test]
    fn random_programs_behave_the_same_once_optimized(
        source in program(),
        sensors in prop::collection::vec(-3i64..6, 4),
        cells in prop::collection::vec(-3i64..6, 4),
        rands in prop::collection::vec(-3i64..6, 1..4),
        act in any::<bool>(),
    ) {
        let mut world = world(&sensors);
        world.act = act;
        world.rands = VecDeque::from(rands);
        let mut mem = [0; 256];
        mem[..4].copy_from_slice(&cells);
        compare(&source, mem, &world);
    }
}
