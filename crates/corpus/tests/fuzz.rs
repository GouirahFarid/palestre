#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Le fuzzer différentiel (D-020). Sans le serveur d'un autre groupe, ce qui tient lieu de machine d'en face est notre
//! propre VM, faussée exprès en un point : le fuzzer doit trouver chacune de ces machines.

use std::collections::BTreeSet;
use std::net::TcpListener;
use std::num::NonZeroU16;
use std::thread;

use corpus::{
    Backend, BackendError, Case, CaseFailure, Divergence, Expectation, InProcess, Reason, Remote,
    check_case, generate, load_case, minimize, write_case,
};
use exec::server::{ServerConfig, serve};
use pbc::{Fault, Op, Program};
use vm::{Action, Env, Machine, Memory, Report, run_with};

const SEED: u64 = 2026;

fn cases(count: u64) -> Vec<Case> {
    (0..count)
        .map(|index| generate(SEED, index).unwrap())
        .collect()
}

/// Le premier cas sur lequel `backend` ne fait pas ce que fait notre VM.
fn first_divergence(cases: &[Case], backend: &mut dyn Backend) -> Option<(usize, CaseFailure)> {
    cases
        .iter()
        .enumerate()
        .find_map(|(index, case)| Some((index, check_case(case, backend).err()?)))
}

fn load(bytes: &[u8]) -> Result<Program, BackendError> {
    Program::load(bytes).map_err(|_| BackendError::Refused)
}

/// Notre VM, mais qui lit l'opcode `from` comme `to`. Les deux ont la même taille : le reste du code ne bouge pas.
struct Confuses {
    from: Op,
    to: Op,
}

impl Backend for Confuses {
    fn accepts(&mut self, program: &[u8]) -> Result<bool, BackendError> {
        InProcess.accepts(program)
    }

    fn execute(
        &mut self,
        program: &[u8],
        mem: &Memory,
        budget: NonZeroU16,
        env: &mut dyn Env,
    ) -> Result<Report, BackendError> {
        let program = load(program)?;
        let mut code = program.code().to_vec();
        let mut pc = 0;
        while pc < code.len() {
            match pbc::decode(&code, pc) {
                Ok(instr) => {
                    if instr.op() == self.from {
                        code[pc] = self.to.byte();
                    }
                    pc += instr.size();
                }
                Err(_) => pc += 1,
            }
        }
        let confused = Program::new(program.constants().to_vec(), code).unwrap();
        Ok(run_with(Machine::new(&confused, *mem, budget), env))
    }
}

/// Notre VM, dont le résultat est retouché après coup.
struct Retouched(fn(&Memory, &mut Report));

impl Backend for Retouched {
    fn accepts(&mut self, program: &[u8]) -> Result<bool, BackendError> {
        InProcess.accepts(program)
    }

    fn execute(
        &mut self,
        program: &[u8],
        mem: &Memory,
        budget: NonZeroU16,
        env: &mut dyn Env,
    ) -> Result<Report, BackendError> {
        let mut report = InProcess.execute(program, mem, budget, env)?;
        (self.0)(mem, &mut report);
        Ok(report)
    }
}

/// Notre VM, qui répond 0 à `RAND` sans poser la question au client.
struct OwnRand;

struct Silent<'e>(&'e mut dyn Env);

impl Env for Silent<'_> {
    fn sense(&mut self, k: u8) -> Result<i64, Fault> {
        self.0.sense(k)
    }
    fn act(&mut self, action: Action) -> bool {
        self.0.act(action)
    }
    fn rand(&mut self) -> i64 {
        0
    }
}

impl Backend for OwnRand {
    fn accepts(&mut self, program: &[u8]) -> Result<bool, BackendError> {
        InProcess.accepts(program)
    }

    fn execute(
        &mut self,
        program: &[u8],
        mem: &Memory,
        budget: NonZeroU16,
        env: &mut dyn Env,
    ) -> Result<Report, BackendError> {
        InProcess.execute(program, mem, budget, &mut Silent(env))
    }
}

/// Notre VM derrière un chargeur trop tolérant : le fichier est retouché avant d'être chargé.
struct Lenient(fn(&[u8]) -> Vec<u8>);

impl Backend for Lenient {
    fn accepts(&mut self, program: &[u8]) -> Result<bool, BackendError> {
        Ok(InProcess.accepts(program)? || InProcess.accepts(&(self.0)(program))?)
    }

    fn execute(
        &mut self,
        program: &[u8],
        mem: &Memory,
        budget: NonZeroU16,
        env: &mut dyn Env,
    ) -> Result<Report, BackendError> {
        match InProcess.execute(program, mem, budget, env) {
            Err(BackendError::Refused) => InProcess.execute(&(self.0)(program), mem, budget, env),
            other => other,
        }
    }
}

#[test]
fn the_same_seed_and_number_give_the_same_case() {
    for index in 0..200 {
        assert_eq!(
            generate(SEED, index).unwrap(),
            generate(SEED, index).unwrap()
        );
    }
    let programs: BTreeSet<Vec<u8>> = cases(200).into_iter().map(|case| case.program).collect();
    assert!(
        programs.len() > 190,
        "{} programmes distincts sur 200",
        programs.len()
    );
    assert_ne!(
        generate(1, 0).unwrap().program,
        generate(2, 0).unwrap().program
    );
}

#[test]
fn a_case_does_not_depend_on_the_ones_before_it() {
    // Le cas 137 se retrouve seul : c'est ce que promet `--first 137 --cases 1`.
    let all = cases(200);
    assert_eq!(generate(SEED, 137).unwrap(), all[137]);
    assert_eq!(all[137].name, "fuzz-s2026-000137");
}

#[test]
fn every_generated_case_passes_in_our_own_machine() {
    // Les réponses notées pendant l'exécution de référence suffisent à la rejouer à l'identique.
    let cases = cases(3000);
    let failure = first_divergence(&cases, &mut InProcess);
    assert!(failure.is_none(), "{}", failure.unwrap().1);
}

#[test]
fn our_server_never_diverges_from_our_machine() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || serve(listener, &ServerConfig::default()));
    let failure = first_divergence(&cases(400), &mut Remote::new(addr));
    assert!(failure.is_none(), "{}", failure.unwrap().1);
}

#[test]
fn every_fault_and_the_refusal_are_reached() {
    let mut seen = BTreeSet::new();
    let (mut refused, mut clean, mut executions) = (0, 0, 0);
    for case in cases(3000) {
        match case.expectation {
            Expectation::Refused { fault } => {
                assert_eq!(fault, "BadHeader");
                refused += 1;
            }
            Expectation::Runs(execs) => {
                for exec in execs {
                    executions += 1;
                    match exec.expected.fault {
                        Some(fault) => {
                            seen.insert(fault.as_str());
                        }
                        None => clean += 1,
                    }
                }
            }
        }
    }
    let missing: Vec<&str> = Fault::ALL
        .iter()
        .map(|fault| fault.as_str())
        .filter(|name| !seen.contains(name))
        .collect();
    assert!(missing.is_empty(), "fautes jamais atteintes : {missing:?}");
    // Ni tout refusé, ni tout en faute : le générateur ne passe pas son temps sur un seul chemin.
    assert!(
        (100..600).contains(&refused),
        "{refused} refus sur 3000 cas"
    );
    assert!(
        clean * 10 > executions,
        "{clean} exécutions sans faute sur {executions}"
    );
}

#[test]
fn the_exact_budget_and_one_less_are_both_tried() {
    // La frontière de B.2 : avec `g` de gaz le résultat est le même, avec `g − 1` c'est `OutOfGas`.
    let mut frontiers = 0;
    for case in cases(500) {
        let Expectation::Runs(execs) = case.expectation else {
            continue;
        };
        let [first, exact, short] = execs.as_slice() else {
            continue;
        };
        // Un programme qui lit son gaz restant (`GAS`) ne fait pas la même chose avec un autre budget.
        let code = Program::load(&case.program).unwrap();
        if code.code().contains(&Op::Gas.byte()) {
            continue;
        }
        assert_eq!(exact.budget.get(), first.expected.gas_used);
        assert_eq!(exact.expected, first.expected);
        assert_eq!(exact.calls, first.calls);
        assert_eq!(short.budget.get(), first.expected.gas_used - 1);
        assert_eq!(short.expected.fault, Some(Fault::OutOfGas));
        frontiers += 1;
    }
    assert!(frontiers > 150, "{frontiers} frontières sur 500 cas");
}

#[test]
fn a_written_case_reads_back_equal() {
    let root = std::env::temp_dir().join(format!("palestre-fuzz-write-{}", std::process::id()));
    for case in cases(300) {
        let dir = write_case(&root, &case).unwrap();
        assert_eq!(load_case(&dir).unwrap(), case);
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// Un autre opcode de même taille : le suivant dans la table de B.3.
fn neighbour(op: Op) -> Op {
    let at = Op::ALL.iter().position(|&other| other == op).unwrap();
    (1..Op::ALL.len())
        .map(|step| Op::ALL[(at + step) % Op::ALL.len()])
        .find(|other| other.size() == op.size())
        .unwrap()
}

#[test]
fn a_machine_that_confuses_any_opcode_is_caught() {
    // Si un opcode n'était jamais exécuté par un programme généré, la machine qui le confond passerait inaperçue.
    let cases = cases(3000);
    let mut slowest = (0, Op::Halt);
    for op in Op::ALL {
        let mut machine = Confuses {
            from: op,
            to: neighbour(op),
        };
        let found = first_divergence(&cases, &mut machine);
        let Some((index, _)) = found else {
            panic!(
                "{} lu comme {} : rien trouvé en 3000 cas",
                op.mnemonic(),
                neighbour(op).mnemonic()
            );
        };
        if index > slowest.0 {
            slowest = (index, op);
        }
    }
    // Le plus lent est `SWAP` lu comme `OVER` : les deux laissent les mêmes valeurs aux deux premières places, seule
    // la profondeur change. Il faut un programme qui regarde plus bas dans la pile.
    assert!(
        slowest.0 < 1500,
        "{} n'est trouvé qu'au cas {}",
        slowest.1.mnemonic(),
        slowest.0
    );
}

#[test]
fn machines_wrong_on_one_rule_are_caught() {
    let cases = cases(2000);
    let field = |backend: &mut dyn Backend| match first_divergence(&cases, backend) {
        Some((_, failure)) => match failure.reason {
            Reason::Diverged(divergence) => divergence,
            Reason::Backend(error) => panic!("{error}"),
        },
        None => panic!("rien trouvé en 2000 cas"),
    };
    // Une faute ne restaure pas la mémoire : c'est l'arène qui le fait, pas la machine (E.2).
    let restores = field(&mut Retouched(|initial, report| {
        if report.fault.is_some() {
            report.mem = *initial;
        }
    }));
    assert!(matches!(restores, Divergence::Mem { .. }), "{restores}");
    // L'action tentée reste dans le résultat, même si une faute suit (K.3).
    let forgets = field(&mut Retouched(|_, report| {
        if report.fault.is_some() {
            report.act = None;
        }
    }));
    assert!(matches!(forgets, Divergence::Act { .. }), "{forgets}");
    // Le gaz d'une instruction est prélevé avant qu'elle ne faute (B.2).
    let free_fault = field(&mut Retouched(|_, report| {
        if report.fault == Some(Fault::DivByZero) {
            report.gas_used -= Op::Div.gas();
        }
    }));
    assert!(
        matches!(free_fault, Divergence::GasUsed { .. }),
        "{free_fault}"
    );
    // Un rappel de moins se voit dans le transcript, même si le résultat final coïncide (K.5).
    let silent = field(&mut OwnRand);
    assert!(matches!(silent, Divergence::Calls { .. }), "{silent}");
    // Un chargeur qui tolère un octet en trop, puis un qui ignore l'octet `flags` (A.2).
    for lenient in [
        Lenient(|bytes| bytes[..bytes.len().saturating_sub(1)].to_vec()),
        Lenient(|bytes| {
            let mut bytes = bytes.to_vec();
            if let Some(flags) = bytes.get_mut(5) {
                *flags = 0;
            }
            bytes
        }),
    ] {
        let mut lenient = lenient;
        let accepted = field(&mut lenient);
        assert_eq!(accepted, Divergence::ExpectedRefusal);
    }
}

#[test]
fn a_divergence_is_reduced_to_a_smaller_case_that_still_diverges() {
    let cases = cases(2000);
    let mut machine = Retouched(|initial, report| {
        if report.fault.is_some() {
            report.mem = *initial;
        }
    });
    let (index, failure) = first_divergence(&cases, &mut machine).unwrap();
    let reduced = minimize(&cases[index], &failure, &mut machine);

    let code = |case: &Case| Program::load(&case.program).unwrap().code().len();
    assert!(
        code(&reduced) < code(&cases[index]),
        "{} octets",
        code(&reduced)
    );
    // Écrire une cellule puis fauter : un `STOREX` et ses deux `PUSHI16` suffisent, soit sept octets.
    assert!(
        code(&reduced) <= 8,
        "{} octets : {:02x?}",
        code(&reduced),
        reduced.program
    );
    let Expectation::Runs(execs) = &reduced.expectation else {
        panic!("le cas réduit s'exécute");
    };
    assert_eq!(execs.len(), 1);
    assert_eq!(reduced.name, cases[index].name);
    assert!(reduced.description.ends_with("(reduced)"));
    // Il diverge encore sur le même champ, et notre VM fait toujours ce qu'il attend.
    let again = check_case(&reduced, &mut machine).unwrap_err();
    assert!(
        matches!(again.reason, Reason::Diverged(Divergence::Mem { .. })),
        "{again}"
    );
    check_case(&reduced, &mut InProcess).unwrap();
}

#[test]
fn a_loading_disagreement_is_left_as_it_is() {
    let cases = cases(2000);
    let mut lenient = Lenient(|bytes| bytes[..bytes.len().saturating_sub(1)].to_vec());
    let (index, failure) = first_divergence(&cases, &mut lenient).unwrap();
    assert_eq!(
        minimize(&cases[index], &failure, &mut lenient),
        cases[index]
    );
}
