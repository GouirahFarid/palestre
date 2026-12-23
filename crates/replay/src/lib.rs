//! Rejeu visuel d'un match (D-023) : une page HTML statique tirée d'un `arena::MatchLog`.
//!
//! La page ne contient aucun script : le plateau est un SVG, la lecture une animation CSS, et le tour par tour passe
//! par l'adresse de la page (`#t41`, voir `style.css`).
//!
//! Rien n'est recalculé. Chaque image montre un état écrit dans le journal, et la position d'un agent vient de cet
//! état, jamais de son action. Le plateau est en unités de case : un nombre du journal est recopié tel quel dans la
//! page, sans aucun calcul, donc un journal aux nombres absurdes ne peut ni déborder ni faire boucler `render`.
//!
//! Tout ce qui est recopié est un nombre ou un nom fixe (`Fault::as_str`, `ActKind::name`) : la page ne contient
//! aucun texte venu de l'extérieur, et rien n'est donc à échapper.

use std::fmt::Write as _;
use std::iter::once;

use arena::{AgentTurn, AgentView, MatchLog, TurnLog, WorldSnapshot};
use vm::ActKind;

const STYLE: &str = include_str!("style.css");

/// Nombre de valeurs de trace écrites par agent et par tour ; les suivantes sont comptées, pas écrites.
const TRACE_SHOWN: usize = 16;

/// Nombre de couleurs d'agent dans `style.css` (`.a0` à `.a3`).
const COLORS: i64 = 4;

pub struct Options {
    /// Durée d'une image pendant la lecture, en millisecondes.
    pub step_ms: u32,
}

impl Default for Options {
    fn default() -> Options {
        Options { step_ms: 400 }
    }
}

/// Ce qu'une image montre : le départ, l'état après un tour, ou l'état final.
enum Moment<'a> {
    Start,
    Turn(&'a TurnLog),
    End(Option<i64>),
}

impl Moment<'_> {
    fn title(&self) -> String {
        match self {
            Moment::Start => "Départ".to_string(),
            Moment::Turn(turn) => format!("Tour {}", turn.turn),
            Moment::End(Some(id)) => format!("Fin : l'agent {id} gagne"),
            Moment::End(None) => "Fin : match nul".to_string(),
        }
    }

    /// Les entrées du tour ; aucune au départ et à la fin.
    fn played(&self) -> &[AgentTurn] {
        match self {
            Moment::Turn(turn) => &turn.agents,
            Moment::Start | Moment::End(_) => &[],
        }
    }

    /// La classe du trait de la frise : `f` si un agent a fauté, `r` si une action a été refusée.
    fn mark(&self) -> &'static str {
        let played = self.played();
        if played.iter().any(|agent| agent.fault.is_some()) {
            " class=\"f\""
        } else if played
            .iter()
            .any(|agent| agent.act.is_some_and(|act| !act.ok))
        {
            " class=\"r\""
        } else {
            ""
        }
    }
}

/// La page entière : une image pour le départ, une par tour, une pour l'état final. Le même journal donne la même
/// page, à l'octet près.
pub fn render(log: &MatchLog, options: &Options) -> String {
    let moments: Vec<(Moment, &WorldSnapshot)> = once((Moment::Start, &log.start))
        .chain(
            log.turns
                .iter()
                .map(|turn| (Moment::Turn(turn), &turn.after)),
        )
        .chain(once((Moment::End(log.winner), &log.final_state)))
        .collect();
    let last = moments.len().saturating_sub(1);

    let mut page = String::new();
    head(&mut page, log, last);
    frise(&mut page, &moments);
    board(&mut page, log);
    let _ = writeln!(page, "<main style=\"--dt:{}ms\">", options.step_ms);
    for (rank, (moment, world)) in moments.iter().enumerate() {
        frame(&mut page, log, rank, last, moment, world);
    }
    page.push_str("</main>\n</body>\n</html>\n");
    page
}

fn head(page: &mut String, log: &MatchLog, last: usize) {
    let outcome = match log.winner {
        Some(id) => format!("Vainqueur : agent {id}"),
        None => "Match nul".to_string(),
    };
    let _ = write!(
        page,
        "<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\"/>\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"/>\n\
         <title>Rejeu du match</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n\
         <header>\n<h1>Rejeu du match</h1>\n\
         <p class=\"outcome\">{outcome} · {turns} tours joués · plateau de {width} × {height} cases</p>\n\
         <p class=\"controls\"><label><input type=\"checkbox\" id=\"pause\"/> pause</label>\
         <a href=\"#t0\">⏮ départ</a><a href=\"#\">▶ lecture depuis le début</a>\
         <a href=\"#t{last}\">fin ⏭</a></p>\n",
        turns = log.turns.len(),
        width = log.width,
        height = log.height,
    );
}

/// Un lien par image, coloré quand le tour a une faute ou une action refusée.
fn frise(page: &mut String, moments: &[(Moment, &WorldSnapshot)]) {
    page.push_str(
        "<p class=\"legend\">Un trait par image : rouge, un agent a fauté ; orange, une action a été refusée. \
         Cliquer sur un trait arrête la lecture sur cette image.</p>\n<nav class=\"frise\">",
    );
    for (rank, (moment, _)) in moments.iter().enumerate() {
        let _ = write!(
            page,
            "<a href=\"#t{rank}\"{} title=\"{}\"></a>",
            moment.mark(),
            moment.title()
        );
    }
    page.push_str("</nav>\n</header>\n");
}

/// Ce qui ne change pas d'une image à l'autre, écrit une fois : le sol, le quadrillage et les murs. Le quadrillage
/// est un motif, pas une boucle sur les cases.
fn board(page: &mut String, log: &MatchLog) {
    let _ = write!(
        page,
        "<svg class=\"defs\" width=\"0\" height=\"0\" aria-hidden=\"true\"><defs>\
         <pattern id=\"grid\" width=\"1\" height=\"1\" patternUnits=\"userSpaceOnUse\">\
         <path class=\"rule\" d=\"M1 0H0V1\"/></pattern>\
         <g id=\"board\"><rect class=\"floor\" width=\"{width}\" height=\"{height}\"/>\
         <rect fill=\"url(#grid)\" width=\"{width}\" height=\"{height}\"/>",
        width = log.width,
        height = log.height,
    );
    for (x, y) in &log.walls {
        let _ = write!(
            page,
            "<rect class=\"wall\" x=\"{x}\" y=\"{y}\" width=\"1\" height=\"1\"/>"
        );
    }
    let _ = writeln!(
        page,
        "<rect class=\"edge\" width=\"{}\" height=\"{}\"/></g></defs></svg>",
        log.width, log.height
    );
}

fn frame(
    page: &mut String,
    log: &MatchLog,
    rank: usize,
    last: usize,
    moment: &Moment,
    world: &WorldSnapshot,
) {
    let title = moment.title();
    let _ = write!(
        page,
        "<section class=\"frame\" id=\"t{rank}\" style=\"--i:{rank}\">\n\
         <progress max=\"{last}\" value=\"{rank}\"></progress>\n<div class=\"bar\">"
    );
    match rank.checked_sub(1) {
        Some(previous) => {
            let _ = write!(page, "<a href=\"#t{previous}\">← précédent</a>");
        }
        None => page.push_str("<span class=\"off\">← précédent</span>"),
    }
    let _ = write!(page, "<h2>{title}</h2>");
    if rank < last {
        let _ = write!(
            page,
            "<a href=\"#t{}\">suivant →</a>",
            rank.saturating_add(1)
        );
    } else {
        page.push_str("<span class=\"off\">suivant →</span>");
    }
    let _ = write!(
        page,
        "</div>\n<div class=\"view\">\n\
         <svg class=\"board\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{title}\"><use href=\"#board\"/>",
        log.width, log.height
    );
    for (x, y, quantity) in &world.resources {
        let _ = write!(
            page,
            "<g class=\"res\" transform=\"translate({x} {y})\">\
             <rect x=\".1\" y=\".1\" width=\".8\" height=\".8\" rx=\".12\"/>\
             <text x=\".76\" y=\".78\">{quantity}</text></g>"
        );
    }
    for agent in &world.agents {
        let _ = write!(
            page,
            "<g class=\"agent {}\" transform=\"translate({} {})\">\
             <circle cx=\".5\" cy=\".5\" r=\".28\"/><text x=\".5\" y=\".5\">{}</text></g>",
            classes(agent),
            agent.x,
            agent.y,
            agent.id
        );
    }
    page.push_str("</svg>\n<div class=\"cards\">\n");
    let played = moment.played();
    for agent in &world.agents {
        card(page, agent, moment, played);
    }
    // Une entrée du tour dont l'agent n'est pas dans l'état : elle est écrite dans le journal, donc montrée.
    for entry in played {
        if !world.agents.iter().any(|agent| agent.id == entry.id) {
            let _ = write!(
                page,
                "<article class=\"card\"><h3>Agent {} <small>absent de l'état</small></h3>",
                entry.id
            );
            did(page, entry);
            page.push_str("</article>\n");
        }
    }
    page.push_str("</div>\n</div>\n</section>\n");
}

/// La couleur de l'agent, et `dead` s'il est mort.
fn classes(agent: &AgentView) -> String {
    let dead = if agent.alive { "" } else { " dead" };
    format!("a{}{dead}", agent.id.rem_euclid(COLORS))
}

fn card(page: &mut String, agent: &AgentView, moment: &Moment, played: &[AgentTurn]) {
    let _ = write!(
        page,
        "<article class=\"card {}\"><h3><span class=\"dot\"></span>Agent {} <small>{}</small></h3>\
         <p class=\"stats\"><span>énergie <b>{}</b></span><span>porte <b>{}</b></span>\
         <span>case <b>({}, {})</b></span></p>",
        classes(agent),
        agent.id,
        if agent.alive { "vivant" } else { "mort" },
        agent.energy,
        agent.carried,
        agent.x,
        agent.y
    );
    if matches!(moment, Moment::Turn(_)) {
        let mut idle = true;
        for entry in played.iter().filter(|entry| entry.id == agent.id) {
            did(page, entry);
            idle = false;
        }
        if idle {
            page.push_str("<p class=\"did idle\">n'a pas joué ce tour</p>");
        }
    }
    page.push_str("</article>\n");
}

/// Ce qu'un agent a fait pendant un tour : son action et son issue, le gaz, la faute, la trace.
fn did(page: &mut String, entry: &AgentTurn) {
    page.push_str("<p class=\"did\">");
    match entry.act {
        Some(act) => {
            let _ = write!(page, "{} {}", act.action.kind.name(), act.action.arg);
            if let Some(name) = direction(act.action.kind, act.action.arg) {
                let _ = write!(page, " ({name})");
            }
            page.push_str(if act.ok {
                " : acceptée"
            } else {
                " : <span class=\"refused\">refusée</span>"
            });
        }
        None => page.push_str("aucune action"),
    }
    let _ = write!(page, " · {} de gaz", entry.gas_used);
    if let Some(fault) = entry.fault {
        let _ = write!(
            page,
            " · <span class=\"fault\">faute : {}</span>",
            fault.as_str()
        );
    }
    page.push_str("</p>");
    if !entry.trace.is_empty() {
        let shown: Vec<String> = entry
            .trace
            .iter()
            .take(TRACE_SHOWN)
            .map(i64::to_string)
            .collect();
        let _ = write!(page, "<p class=\"trace\">trace : {}", shown.join(", "));
        if let Some(more) = entry
            .trace
            .len()
            .checked_sub(TRACE_SHOWN)
            .filter(|&more| more > 0)
        {
            let _ = write!(page, "… et {more} autres");
        }
        page.push_str("</p>");
    }
}

/// Le nom d'une direction de `MOVE` (E.2). C'est la seule chose que la page sait des règles : une étiquette, pas un
/// calcul. Un argument hors de la table est montré sans nom.
fn direction(kind: ActKind, arg: i64) -> Option<&'static str> {
    match (kind, arg) {
        (ActKind::Move, 0) => Some("nord"),
        (ActKind::Move, 1) => Some("est"),
        (ActKind::Move, 2) => Some("sud"),
        (ActKind::Move, 3) => Some("ouest"),
        _ => None,
    }
}
