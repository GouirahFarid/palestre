#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Nos cas d'interopérabilité (`interop/README.md`) : les ordres de vérification de D-005 qu'aucun cas public ne
//! fixe. Ici ils ne prouvent que leur cohérence avec notre VM ; ils sont faits pour être rejoués ailleurs.

use std::path::PathBuf;

use corpus::{Call, Expectation, InProcess, check_case, load_corpus};
use pbc::Fault;

fn interop() -> Vec<corpus::Case> {
    load_corpus(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../interop")).unwrap()
}

#[test]
fn our_vm_agrees_with_every_interop_case() {
    let cases = interop();
    assert_eq!(cases.len(), 7);
    for case in &cases {
        if let Err(failure) = check_case(case, &mut InProcess) {
            panic!("{} : {:?}", case.name, failure.reason);
        }
    }
}

/// Ce que chaque cas attend, écrit une seconde fois : un `expected.json` régénéré après un changement de la VM ne
/// peut pas déplacer une décision de D-005 sans que ce test le dise.
#[test]
fn each_case_pins_the_ordering_d005_chose() {
    let expected = [
        ("901-stack-sense-on-a-full-stack", Fault::StackOverflow, 1),
        ("902-stack-rand-on-a-full-stack", Fault::StackOverflow, 1),
        (
            "903-stack-const-out-of-table-on-a-full-stack",
            Fault::BadConst,
            0,
        ),
        (
            "904-call-bad-target-with-a-full-call-stack",
            Fault::CallStackOverflow,
            0,
        ),
        (
            "905-act-unknown-action-on-an-empty-stack",
            Fault::StackUnderflow,
            0,
        ),
        (
            "906-act-second-act-with-an-unknown-action",
            Fault::BadAction,
            1,
        ),
        (
            "907-act-second-act-on-an-empty-stack",
            Fault::StackUnderflow,
            1,
        ),
    ];
    let cases = interop();
    for (name, fault, callbacks) in expected {
        let case = cases
            .iter()
            .find(|case| case.name.ends_with(name))
            .unwrap_or_else(|| panic!("{name} manque"));
        let Expectation::Runs(execs) = &case.expectation else {
            panic!("{name} : une exécution attendue")
        };
        assert_eq!(execs.len(), 1, "{name}");
        assert_eq!(execs[0].expected.fault, Some(fault), "{name}");
        assert_eq!(execs[0].calls.len(), callbacks, "{name}");
    }
    // 901 et 902 : c'est bien la question qui part avant la faute, pas un autre rappel.
    let calls = |name: &str| {
        let case = cases.iter().find(|case| case.name.ends_with(name)).unwrap();
        let Expectation::Runs(execs) = &case.expectation else {
            panic!("{name}")
        };
        execs[0].calls.clone()
    };
    assert!(matches!(
        calls("901-stack-sense-on-a-full-stack")[0],
        Call::Sense { .. }
    ));
    assert!(matches!(
        calls("902-stack-rand-on-a-full-stack")[0],
        Call::Rand { .. }
    ));
}
