//! Le tournoi : toutes les paires d'agents, des deux côtés, sur chaque carte et chaque graine (D-018).
//!
//! Il n'ajoute aucune règle à l'annexe E : chaque match est un appel à `play`. Le tournoi choisit qui joue, où et avec
//! quelle graine, puis il compte.

use pbc::Program;

use crate::{Config, Map, MatchLog, play};

/// Points d'une victoire ; un nul en vaut la moitié, une défaite aucun. Chaque match distribue donc 2 points.
const WIN: u32 = 2;
const DRAW: u32 = 1;

/// Un match du tournoi, avec ce qu'il faut pour le rejouer seul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Played {
    /// Les deux inscrits, par leur indice : `sides[0]` part de la case `A` et joue en premier (E.2).
    pub sides: [usize; 2],
    /// L'indice de la carte.
    pub map: usize,
    /// La graine du générateur qui a répondu aux `RAND`.
    pub seed: u64,
    /// Le nombre de tours joués.
    pub turns: usize,
    /// `(carried, energy)` de chaque côté à la fin : les deux critères de E.5, dans leur ordre.
    pub scores: [(i64, i64); 2],
    /// Le côté vainqueur, `0` ou `1` ; `None` pour un match nul.
    pub winner: Option<usize>,
}

/// Le bilan d'un inscrit sur tout le tournoi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// L'indice de l'inscrit.
    pub entrant: usize,
    pub played: u32,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    /// La somme des `carried` finaux, premier départage.
    pub carried: i64,
    /// La somme des `energy` finales, second départage.
    pub energy: i64,
}

impl Standing {
    fn new(entrant: usize) -> Standing {
        Standing {
            entrant,
            played: 0,
            won: 0,
            drawn: 0,
            lost: 0,
            carried: 0,
            energy: 0,
        }
    }

    pub fn points(&self) -> u32 {
        self.won
            .saturating_mul(WIN)
            .saturating_add(self.drawn.saturating_mul(DRAW))
    }

    /// Ce qui classe : les points, puis les deux critères de E.5. L'indice de l'inscrit n'y est pas, exprès.
    fn key(&self) -> (u32, i64, i64) {
        (self.points(), self.carried, self.energy)
    }

    fn record(&mut self, side: usize, played: &Played) {
        self.played = self.played.saturating_add(1);
        match played.winner {
            Some(winner) if winner == side => self.won = self.won.saturating_add(1),
            Some(_) => self.lost = self.lost.saturating_add(1),
            None => self.drawn = self.drawn.saturating_add(1),
        }
        if let Some((carried, energy)) = played.scores.get(side) {
            self.carried = self.carried.saturating_add(*carried);
            self.energy = self.energy.saturating_add(*energy);
        }
    }
}

/// Tous les matches, dans l'ordre où ils ont été joués, et le classement, du meilleur au moins bon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tournament {
    pub matches: Vec<Played>,
    pub standings: Vec<Standing>,
}

impl Tournament {
    /// Le rang d'un bilan, à partir de 1 : un de plus que le nombre de bilans strictement meilleurs. Deux bilans à
    /// égalité complète partagent donc le même rang, comme E.5 fait match nul plutôt que de départager par
    /// l'identifiant.
    pub fn rank(&self, standing: &Standing) -> usize {
        self.standings
            .iter()
            .filter(|other| other.key() > standing.key())
            .count()
            .saturating_add(1)
    }
}

/// Joue le tournoi : pour chaque carte, chaque graine, et chaque paire ordonnée `(i, j)` d'inscrits distincts, un
/// match où `i` part de `A` et `j` de `B`. Chaque paire se rencontre donc des deux côtés. La graine de `config` est
/// remplacée par celle du match ; ses autres réglages valent pour tous.
pub fn tournament(
    programs: &[&Program],
    maps: &[Map],
    seeds: &[u64],
    config: &Config,
) -> Tournament {
    let mut matches = Vec::new();
    for (map_index, map) in maps.iter().enumerate() {
        for &seed in seeds {
            let config = Config {
                seed,
                ..config.clone()
            };
            for (i, a) in programs.iter().enumerate() {
                for (j, b) in programs.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let log = play([a, b], map, &config);
                    matches.push(played([i, j], map_index, seed, &log));
                }
            }
        }
    }

    let mut standings: Vec<Standing> = (0..programs.len()).map(Standing::new).collect();
    for played in &matches {
        for (side, entrant) in played.sides.iter().enumerate() {
            if let Some(standing) = standings.get_mut(*entrant) {
                standing.record(side, played);
            }
        }
    }
    // Tri stable : à égalité complète, l'ordre d'inscription est gardé pour l'affichage, mais le rang est partagé.
    standings.sort_by_key(|standing| std::cmp::Reverse(standing.key()));
    Tournament { matches, standings }
}

/// Ce que le tournoi retient d'un match. Dans le journal, l'agent du côté `s` porte l'identifiant `s` (E.1).
fn played(sides: [usize; 2], map: usize, seed: u64, log: &MatchLog) -> Played {
    let score = |side: i64| {
        log.final_state
            .agents
            .iter()
            .find(|agent| agent.id == side)
            .map_or((0, 0), |agent| (agent.carried, agent.energy))
    };
    Played {
        sides,
        map,
        seed,
        turns: log.turns.len(),
        scores: [score(0), score(1)],
        winner: log.winner.and_then(|id| usize::try_from(id).ok()),
    }
}
