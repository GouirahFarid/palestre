#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Le tournoi (D-018) : toutes les paires, des deux côtés, et un classement qui ne dépend ni du nom ni de l'ordre
//! d'inscription.

use arena::{Config, Map, Standing, Tournament, play, tournament};
use pbc::Program;

fn agent(src: &str) -> Program {
    asm::assemble(src).unwrap()
}

/// Ne fait rien.
fn idler() -> Program {
    agent("HALT\n")
}

/// Ramasse ce qui est sur sa case, sinon avance vers l'est.
fn east() -> Program {
    agent(
        "SENSE 4\nJZ go\nPUSHI16 0\nACT 1\nHALT\n\
         go:\nJUMPDEST\nPUSHI16 1\nACT 0\nHALT\n",
    )
}

/// Ramasse ce qui est sur sa case, sinon avance dans une direction tirée au sort : son parcours dépend de la graine.
fn drunk() -> Program {
    agent(
        "SENSE 4\nJZ go\nPUSHI16 0\nACT 1\nHALT\n\
         go:\nJUMPDEST\nRAND\nPUSHI16 3\nAND\nACT 0\nHALT\n",
    )
}

fn maps() -> Vec<Map> {
    vec![
        Map::parse("A2..3\n..#..\n1...B\n").unwrap(),
        Map::parse("A.1.B\n").unwrap(),
    ]
}

fn config() -> Config {
    Config {
        turns_max: 40,
        initial_energy: 30,
        ..Config::default()
    }
}

fn run(programs: &[&Program]) -> Tournament {
    tournament(programs, &maps(), &[0, 1, 2], &config())
}

/// Le bilan de l'inscrit `entrant`, sans son indice : ce qui doit rester vrai quand l'ordre d'inscription change.
fn record(result: &Tournament, entrant: usize) -> (u32, u32, u32, u32, i64, i64) {
    let s = standing(result, entrant);
    (s.played, s.won, s.drawn, s.lost, s.carried, s.energy)
}

fn standing(result: &Tournament, entrant: usize) -> Standing {
    *result
        .standings
        .iter()
        .find(|standing| standing.entrant == entrant)
        .unwrap()
}

#[test]
fn the_same_inputs_give_the_same_tournament() {
    let (idler, east, drunk) = (idler(), east(), drunk());
    assert_eq!(run(&[&idler, &east, &drunk]), run(&[&idler, &east, &drunk]));
}

#[test]
fn every_pair_meets_on_both_sides_on_every_map_and_seed() {
    let (idler, east, drunk) = (idler(), east(), drunk());
    let result = run(&[&idler, &east, &drunk]);
    // n × (n − 1) × cartes × graines.
    assert_eq!(result.matches.len(), 3 * 2 * 2 * 3);
    for map in 0..2 {
        for seed in 0..3 {
            for a in 0..3 {
                for b in 0..3 {
                    let met = result
                        .matches
                        .iter()
                        .filter(|m| m.sides == [a, b] && m.map == map && m.seed == seed)
                        .count();
                    assert_eq!(
                        met,
                        usize::from(a != b),
                        "{a} contre {b}, carte {map}, graine {seed}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_tournament_match_is_exactly_a_match_of_the_arena() {
    // Le tournoi n'ajoute aucune règle : chacun de ses matches se rejoue seul avec `play`.
    let programs = [idler(), east(), drunk()];
    let result = run(&[&programs[0], &programs[1], &programs[2]]);
    let maps = maps();
    for played in &result.matches {
        let [a, b] = played.sides;
        let log = play(
            [&programs[a], &programs[b]],
            &maps[played.map],
            &Config {
                seed: played.seed,
                ..config()
            },
        );
        assert_eq!(played.turns, log.turns.len());
        assert_eq!(
            played.winner,
            log.winner.map(|id| usize::try_from(id).unwrap())
        );
        for side in 0..2 {
            let view = log.final_state.agents[side];
            assert_eq!(view.id, i64::try_from(side).unwrap());
            assert_eq!(played.scores[side], (view.carried, view.energy));
        }
    }
}

#[test]
fn the_standings_add_up() {
    let (idler, east, drunk) = (idler(), east(), drunk());
    let result = run(&[&idler, &east, &drunk]);
    let matches = u32::try_from(result.matches.len()).unwrap();
    // Chaque match distribue 2 points, et chacun joue contre les deux autres, des deux côtés.
    assert_eq!(
        result.standings.iter().map(Standing::points).sum::<u32>(),
        2 * matches
    );
    assert_eq!(result.standings.len(), 3);
    for standing in &result.standings {
        assert_eq!(standing.played, 2 * 2 * 2 * 3);
        assert_eq!(
            standing.won + standing.drawn + standing.lost,
            standing.played
        );
    }
    // Du meilleur au moins bon.
    let points: Vec<u32> = result.standings.iter().map(Standing::points).collect();
    assert!(
        points.windows(2).all(|pair| pair[0] >= pair[1]),
        "{points:?}"
    );
    // Rien n'est dit ici de qui gagne : celui qui ne fait rien peut battre celui qui s'épuise à marcher (un
    // déplacement coûte de l'énergie, E.4, et un mort lâche tout). Seulement que quelqu'un a gagné quelque chose.
    assert!(result.standings.iter().any(|standing| standing.won > 0));
}

#[test]
fn the_order_of_registration_changes_nobody_s_record() {
    let (idler, east, drunk) = (idler(), east(), drunk());
    let forward = run(&[&idler, &east, &drunk]);
    let backward = run(&[&drunk, &east, &idler]);
    assert_eq!(record(&forward, 0), record(&backward, 2));
    assert_eq!(record(&forward, 1), record(&backward, 1));
    assert_eq!(record(&forward, 2), record(&backward, 0));
    for entrant in 0..3 {
        assert_eq!(
            forward.rank(&standing(&forward, entrant)),
            backward.rank(&standing(&backward, 2 - entrant))
        );
    }
}

#[test]
fn two_identical_programs_end_with_the_same_record_and_share_a_rank() {
    // Chacun joue les mêmes matches que l'autre, des deux côtés : ni le nom ni l'ordre ne les départagent.
    let (first, second, idler) = (drunk(), drunk(), idler());
    let result = run(&[&first, &idler, &second]);
    assert_eq!(record(&result, 0), record(&result, 2));
    assert_eq!(
        result.rank(&standing(&result, 0)),
        result.rank(&standing(&result, 2))
    );
    // Deux ex æquo sur trois : soit premiers tous les deux, et il n'y a pas de rang 2 ; soit deuxièmes tous les deux.
    let ranks: Vec<usize> = result.standings.iter().map(|s| result.rank(s)).collect();
    assert!(ranks == [1, 1, 3] || ranks == [1, 2, 2], "{ranks:?}");
}

#[test]
fn a_tournament_of_idlers_is_all_draws() {
    let (a, b, c) = (idler(), idler(), idler());
    let result = run(&[&a, &b, &c]);
    assert!(result.matches.iter().all(|m| m.winner.is_none()));
    for standing in &result.standings {
        assert_eq!((standing.won, standing.lost), (0, 0));
        assert_eq!(standing.points(), standing.played);
        assert_eq!(result.rank(standing), 1);
    }
}

#[test]
fn fewer_than_two_entrants_play_nothing() {
    let idler = idler();
    let alone = run(&[&idler]);
    assert!(alone.matches.is_empty());
    assert_eq!(alone.standings.len(), 1);
    assert_eq!(alone.standings[0].played, 0);
    assert!(run(&[]).standings.is_empty());
}
