#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! La page de rejeu (D-023), lue comme du texte. Ce que ces tests ne voient pas : la page elle-même, à l'écran.

use arena::{AgentTurn, AgentView, Config, Map, MatchLog, TurnLog, WorldSnapshot};
use pbc::Fault;
use replay::{Options, render};
use vm::{ActKind, ActRecord, Action};

fn agent(id: i64, (x, y): (i64, i64), energy: i64, carried: i64, alive: bool) -> AgentView {
    AgentView {
        id,
        x,
        y,
        energy,
        carried,
        alive,
    }
}

fn world(agents: &[AgentView], resources: &[(i64, i64, i64)]) -> WorldSnapshot {
    WorldSnapshot {
        agents: agents.to_vec(),
        resources: resources.to_vec(),
    }
}

fn played(id: i64) -> AgentTurn {
    AgentTurn {
        id,
        gas_used: 0,
        fault: None,
        act: None,
        trace: Vec::new(),
    }
}

fn act(kind: ActKind, arg: i64, ok: bool) -> Option<ActRecord> {
    Some(ActRecord {
        action: Action { kind, arg },
        ok,
    })
}

/// Un journal de `turns` tours où rien ne se passe : un agent, immobile.
fn quiet(turns: u32) -> MatchLog {
    let still = world(&[agent(0, (1, 1), 10, 0, true)], &[]);
    MatchLog {
        width: 4,
        height: 3,
        walls: vec![(2, 2)],
        start: still.clone(),
        turns: (1..=turns)
            .map(|turn| TurnLog {
                turn,
                agents: vec![played(0)],
                after: still.clone(),
            })
            .collect(),
        final_state: still,
        winner: None,
    }
}

fn page(log: &MatchLog) -> String {
    render(log, &Options::default())
}

/// Les images de la page, dans l'ordre.
fn frames(page: &str) -> Vec<&str> {
    page.split("<section class=\"frame\"").skip(1).collect()
}

/// Un journal qu'aucune partie ne peut produire.
fn impossible() -> MatchLog {
    MatchLog {
        width: 12,
        height: 8,
        walls: vec![(4, 1)],
        start: world(
            &[agent(0, (0, 0), 10, 0, true), agent(1, (3, 3), 0, 0, false)],
            &[],
        ),
        turns: vec![TurnLog {
            // Le premier tour porte le numéro 7.
            turn: 7,
            agents: vec![
                // Un pas vers l'est depuis (0, 0), accepté : les règles donneraient (1, 0).
                AgentTurn {
                    act: act(ActKind::Move, 1, true),
                    ..played(0)
                },
                // Un mort qui joue.
                played(1),
            ],
            after: world(
                // L'agent 0 est en (9, 2) et son énergie a monté ; le mort est vivant, sur un mur.
                &[agent(0, (9, 2), 500, 0, true), agent(1, (4, 1), 3, 0, true)],
                // Une ressource est apparue.
                &[(5, 5, 99)],
            ),
        }],
        // L'agent 1 porte plus, et pourtant l'agent 0 gagne.
        final_state: world(
            &[
                agent(0, (9, 2), 500, 0, true),
                agent(1, (4, 1), 3, 50, true),
            ],
            &[],
        ),
        winner: Some(0),
    }
}

#[test]
fn one_image_for_the_start_one_per_turn_and_one_for_the_end() {
    let page = page(&quiet(3));
    let frames = frames(&page);
    let titles = ["Départ", "Tour 1", "Tour 2", "Tour 3", "Fin : match nul"];
    assert_eq!(frames.len(), titles.len());
    for (rank, (frame, title)) in frames.iter().zip(titles).enumerate() {
        assert!(
            frame.starts_with(&format!(" id=\"t{rank}\" style=\"--i:{rank}\">")),
            "{frame}"
        );
        assert!(frame.contains(&format!("<h2>{title}</h2>")), "{frame}");
        assert!(
            frame.contains(&format!("<progress max=\"4\" value=\"{rank}\">")),
            "{frame}"
        );
    }
}

#[test]
fn an_impossible_log_is_shown_as_written() {
    let page = page(&impossible());
    let frames = frames(&page);
    let [start, turn, end] = frames.as_slice() else {
        panic!("{} images", frames.len());
    };

    assert!(start.contains("translate(0 0)"));
    assert!(start.contains("Agent 1 <small>mort</small>"));

    // Le numéro du tour est celui du journal, pas le rang de l'image.
    assert!(turn.contains("<h2>Tour 7</h2>"));
    // La position vient de l'état écrit, pas de l'action : (9, 2), et non (1, 0).
    assert!(turn.contains("MOVE 1 (est) : acceptée"));
    assert!(turn.contains("translate(9 2)"));
    assert!(!turn.contains("translate(1 0)"));
    assert!(turn.contains("énergie <b>500</b>"));
    assert!(turn.contains("Agent 1 <small>vivant</small>"));
    assert!(turn.contains("translate(4 1)"));
    assert!(turn.contains("transform=\"translate(5 5)\""));
    assert!(turn.contains(">99</text>"));

    assert!(end.contains("<h2>Fin : l'agent 0 gagne</h2>"));
    assert!(end.contains("porte <b>50</b>"));
    assert!(page.contains("Vainqueur : agent 0"));
}

#[test]
fn the_page_holds_no_script_and_loads_nothing() {
    for log in [quiet(3), impossible(), real_match()] {
        let page = page(&log).to_lowercase();
        for forbidden in [
            "<script",
            "javascript:",
            "http",
            "//",
            "@import",
            "src=",
            "<link",
            "<iframe",
        ] {
            assert!(!page.contains(forbidden), "{forbidden}");
        }
        // Les seules adresses sont des ancres de la page.
        for (at, _) in page.match_indices("href=\"") {
            assert!(page[at..].starts_with("href=\"#"), "{}", &page[at..at + 40]);
        }
        for (at, _) in page.match_indices("url(") {
            assert!(
                page[at..].starts_with("url(#grid)"),
                "{}",
                &page[at..at + 40]
            );
        }
        // Aucun gestionnaire d'événement : pas d'attribut `on…=`.
        for tag in tags(&page) {
            for word in tag.split_whitespace() {
                assert!(!(word.starts_with("on") && word.contains('=')), "{tag}");
            }
        }
    }
}

/// Le texte de chaque balise, sans ses chevrons.
fn tags(page: &str) -> Vec<&str> {
    page.split('<')
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap())
        .collect()
}

#[test]
fn every_tag_is_closed() {
    for log in [quiet(0), impossible(), real_match()] {
        let page = page(&log);
        let mut open = Vec::new();
        for tag in tags(&page) {
            let name = tag.split_whitespace().next().unwrap().trim_matches('/');
            if tag.starts_with('!') || tag.ends_with('/') {
                continue;
            }
            if tag.starts_with('/') {
                assert_eq!(open.pop(), Some(name), "</{name}> ferme autre chose");
            } else {
                open.push(name);
            }
        }
        assert_eq!(open, Vec::<&str>::new());
        // Une image par état, et le style une seule fois.
        assert_eq!(page.matches("<style>").count(), 1);
        assert_eq!(frames(&page).len(), log.turns.len() + 2);
    }
}

#[test]
fn the_same_log_gives_the_same_page() {
    let log = real_match();
    assert_eq!(page(&log), page(&log));
    assert_eq!(
        page(&log),
        page(&MatchLog::from_json(&log.to_json().unwrap()).unwrap())
    );
}

#[test]
fn links_go_from_one_image_to_its_neighbours() {
    for turns in [0, 1, 5] {
        let page = page(&quiet(turns));
        let frames = frames(&page);
        let last = frames.len() - 1;
        assert!(page.contains(&format!("<a href=\"#t{last}\">fin ⏭</a>")));
        for (rank, frame) in frames.iter().enumerate() {
            let links: Vec<&str> = frame
                .match_indices("href=\"#t")
                .map(|(at, _)| frame[at + 8..].split('"').next().unwrap())
                .collect();
            let mut expected = Vec::new();
            if rank > 0 {
                expected.push((rank - 1).to_string());
            }
            if rank < last {
                expected.push((rank + 1).to_string());
            }
            assert_eq!(links, expected, "image {rank}");
            assert_eq!(
                frame.contains("<span class=\"off\">← précédent</span>"),
                rank == 0
            );
            assert_eq!(
                frame.contains("<span class=\"off\">suivant →</span>"),
                rank == last
            );
        }
        // La frise a un lien par image.
        let frise = page.split("<nav class=\"frise\">").nth(1).unwrap();
        let frise = frise.split("</nav>").next().unwrap();
        assert_eq!(frise.matches("<a href=\"#t").count(), frames.len());
    }
}

#[test]
fn faults_refusals_and_traces_are_shown() {
    let mut log = quiet(4);
    log.turns[0].agents = vec![AgentTurn {
        gas_used: 65535,
        fault: Some(Fault::StackOverflow),
        act: act(ActKind::Take, 3, true),
        trace: (1..=20).collect(),
        ..played(0)
    }];
    log.turns[1].agents = vec![AgentTurn {
        act: act(ActKind::Move, 2, false),
        trace: (1..=16).collect(),
        ..played(0)
    }];
    // Personne ne joue au tour 3 ; au tour 4, l'agent 0 a deux entrées et un agent 9 joue sans être dans l'état.
    log.turns[2].agents = Vec::new();
    log.turns[3].agents = vec![
        AgentTurn {
            gas_used: 11,
            ..played(0)
        },
        AgentTurn {
            gas_used: 22,
            ..played(0)
        },
        AgentTurn {
            gas_used: 33,
            ..played(9)
        },
    ];
    let page = page(&log);
    let frames = frames(&page);

    assert!(frames[1].contains("TAKE 3 : acceptée · 65535 de gaz"));
    assert!(frames[1].contains("<span class=\"fault\">faute : StackOverflow</span>"));
    assert!(
        frames[1]
            .contains("trace : 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16… et 4 autres")
    );

    assert!(frames[2].contains("MOVE 2 (sud) : <span class=\"refused\">refusée</span>"));
    assert!(frames[2].contains("14, 15, 16</p>"));
    assert!(!frames[2].contains("autres"));

    assert!(frames[3].contains("n'a pas joué ce tour"));
    assert!(!frames[1].contains("n'a pas joué ce tour"));

    assert!(frames[4].contains("11 de gaz") && frames[4].contains("22 de gaz"));
    assert!(frames[4].contains("Agent 9 <small>absent de l'état</small>"));
    assert!(frames[4].contains("33 de gaz"));

    // Le départ et la fin ne disent rien d'un tour.
    assert!(!frames[0].contains("class=\"did"));
    assert!(!frames[5].contains("class=\"did"));

    // La frise marque la faute en rouge et le refus en orange, et rien d'autre.
    assert!(page.contains("<a href=\"#t1\" class=\"f\" title=\"Tour 1\"></a>"));
    assert!(page.contains("<a href=\"#t2\" class=\"r\" title=\"Tour 2\"></a>"));
    assert!(page.contains("<a href=\"#t3\" title=\"Tour 3\"></a>"));
    assert_eq!(page.matches(" class=\"f\"").count(), 1);
    assert_eq!(page.matches(" class=\"r\"").count(), 1);
}

#[test]
fn only_a_move_within_the_table_gets_a_direction_name() {
    let names = ["nord", "est", "sud", "ouest"];
    let mut log = quiet(6);
    for (turn, arg) in log.turns.iter_mut().zip(0..) {
        turn.agents[0].act = act(ActKind::Move, arg, true);
    }
    log.turns[5].agents[0].act = act(ActKind::Take, 1, true);
    let page = page(&log);
    let frames = frames(&page);
    for (arg, name) in names.iter().enumerate() {
        assert!(frames[arg + 1].contains(&format!("MOVE {arg} ({name}) : acceptée")));
    }
    assert!(frames[5].contains("MOVE 4 : acceptée"));
    assert!(frames[6].contains("TAKE 1 : acceptée"));
}

#[test]
fn extreme_numbers_are_copied_and_cost_nothing() {
    let far = agent(i64::MIN, (i64::MAX, i64::MIN), i64::MIN, i64::MAX, false);
    let log = MatchLog {
        // Un quadrillage dessiné case par case ne finirait pas.
        width: i64::MAX,
        height: i64::MIN,
        walls: vec![(i64::MIN, i64::MAX)],
        start: world(&[far], &[(i64::MAX, i64::MAX, i64::MIN)]),
        turns: vec![TurnLog {
            turn: u32::MAX,
            agents: vec![AgentTurn {
                gas_used: u16::MAX,
                act: act(ActKind::Move, i64::MIN, false),
                trace: vec![i64::MIN, i64::MAX],
                ..played(i64::MIN)
            }],
            after: world(&[far], &[]),
        }],
        final_state: world(&[far], &[]),
        winner: Some(i64::MAX),
    };
    let page = page(&log);
    let empty = page.len() - include_str!("../src/style.css").len();
    assert!(empty < 8000, "{empty} octets hors style");
    assert!(page.contains(&format!("viewBox=\"0 0 {} {}\"", i64::MAX, i64::MIN)));
    assert!(page.contains(&format!("translate({} {})", i64::MAX, i64::MIN)));
    assert!(page.contains(&format!("<h2>Tour {}</h2>", u32::MAX)));
    assert!(page.contains(&format!("MOVE {} : <span", i64::MIN)));
    assert!(page.contains(&format!("énergie <b>{}</b>", i64::MIN)));
    assert!(page.contains(&format!("Fin : l'agent {} gagne", i64::MAX)));
}

#[test]
fn the_step_lasts_what_was_asked() {
    assert!(page(&quiet(1)).contains("<main style=\"--dt:400ms\">"));
    let fast = render(&quiet(1), &Options { step_ms: 25 });
    assert!(fast.contains("<main style=\"--dt:25ms\">"));
}

/// Le match de la démonstration : le récolteur contre l'inerte, sur la carte par défaut.
fn real_match() -> MatchLog {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let load = |path: &str| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    let harvester = asm::assemble(&load("agents/harvester.asm")).unwrap();
    let idler = asm::assemble(&load("agents/idler.asm")).unwrap();
    let map = Map::parse(&load("maps/default.map")).unwrap();
    arena::play([&harvester, &idler], &map, &Config::default())
}

#[test]
fn a_real_match_is_shown_state_by_state() {
    let log = real_match();
    assert!(log.turns.len() > 10);
    let page = page(&log);
    let frames = frames(&page);
    let states = std::iter::once(&log.start)
        .chain(log.turns.iter().map(|turn| &turn.after))
        .chain(std::iter::once(&log.final_state));
    assert_eq!(frames.len(), log.turns.len() + 2);
    for (frame, state) in frames.iter().zip(states) {
        // Autant d'agents et de ressources dessinés que l'état en contient, chacun à sa case.
        assert_eq!(
            frame.matches("<g class=\"agent ").count(),
            state.agents.len()
        );
        assert_eq!(
            frame.matches("<g class=\"res\"").count(),
            state.resources.len()
        );
        for agent in &state.agents {
            assert!(frame.contains(&format!(
                "transform=\"translate({} {})\"><circle",
                agent.x, agent.y
            )));
            assert!(frame.contains(&format!("énergie <b>{}</b>", agent.energy)));
        }
        for (x, y, quantity) in &state.resources {
            assert!(frame.contains(&format!("translate({x} {y})")));
            assert!(frame.contains(&format!(">{quantity}</text>")));
        }
    }
    // Les murs sont écrits une fois, pas une fois par image.
    assert_eq!(page.matches("class=\"wall\"").count(), log.walls.len());
}
