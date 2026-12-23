# D-023 — Rejeu visuel : une page statique tirée du journal du match, sans script ni dépendance

- **Identifiant :** D-023
- **Date :** 2026-12-23
- **Auteurs :** Chaimae Faris
- **Statut :** proposée
- **Commits concernés :** *à compléter*

## 1. Contexte

Le bonus du README (§6) : « Rejeu visuel — interface visuelle animant le déroulement d'une partie ou l'état de la
machine tour par tour (en consommant passivement les données d'exécution sans recalculer les règles). Le médium est
libre. » Trois phrases du même paragraphe bornent le choix :

- la bibliothèque que cela suppose est à faire valider, comme toute dépendance hors de la liste du §3 ;
- « pas de JavaScript ni TypeScript » ne souffre pas d'exception ;
- c'est « ce qu'un assistant produit le mieux et le plus vite » : un bonus modeste, sur lequel nous serons interrogés.

La donnée existe déjà. `palestre match --log match.json` écrit un `arena::MatchLog` (D-010) : la carte, l'état de
départ, puis pour chaque tour ce que chaque agent a fait (gaz, faute, action et son issue, trace) et l'état du monde
après le tour. Le rejeu n'a rien à calculer : tout ce qu'il montre est écrit dans ce fichier.

## 2. Options envisagées

### Option A — Une interface en terminal avec `ratatui`

Compromis : c'est le médium que le sujet cite en premier, et on y avance ou recule d'une touche. Mais `ratatui` et son
pilote de terminal (`crossterm`) sont hors de la liste du §3 : deux dépendances à faire valider, pour un bonus modeste.
Sans elles, lire une touche sans attendre « Entrée » demande de régler le terminal par un appel système, donc `unsafe`
ou `libc` : interdit ou hors liste.

### Option B — Une page pilotée par notre moteur compilé en WebAssembly

Compromis : le navigateur rejouerait vraiment la partie. Mais un module WASM ne se charge pas seul : il faut un script
pour l'instancier et pour toucher à la page. `wasm-bindgen` écrit ce script à notre place : c'est du JavaScript, même
généré, et une dépendance de plus. Et rejouer la partie dans le navigateur, c'est recalculer les règles, ce que le
bonus demande justement de ne pas faire.

### Option C — Un film dans le terminal, écrit à la main

Des codes d'échappement ANSI et une pause entre deux tours. Compromis : aucune dépendance. Mais on ne revient pas en
arrière, on ne s'arrête pas sur un tour, et le résultat ne se montre que sur la machine qui a le binaire.

### Option D — Une page HTML statique : SVG pour le plateau, CSS pour l'animation

`palestre replay match.json -o rejeu.html` écrit un seul fichier, sans script, sans image ni police externe.
Compromis : aucune dépendance, et le fichier s'ouvre partout, y compris le jour de la soutenance sans notre binaire.
Mais tout ce qui bouge doit s'exprimer en CSS : pas de touche du clavier, pas de curseur de vitesse, et la page pèse
une image par tour.

### Option E — Une image par tour (SVG ou PNG)

Compromis : le plus simple à écrire. Mais ce n'est pas une animation, et cent fichiers ne se feuillettent pas.

## 3. Ce que l'assistant IA a proposé

L'option D, avec ces choix :

- **une crate à part, `replay`, et une fonction pure** : `render(&MatchLog, &Options) -> String`. Pas d'horloge, pas
  de fichier, pas de hasard : le même journal donne la même page, à l'octet près. La commande `palestre replay` lit le
  JSON, appelle `render` et écrit le fichier ;
- **« passivement » devient une propriété testable.** La crate ne lit que le journal : elle n'appelle ni `arena::play`
  ni la machine, et la position d'un agent vient de l'état écrit après le tour, jamais de son action. Le test : un
  journal qu'aucune partie ne peut produire (un agent qui se téléporte, une ressource qui apparaît, un mort qui
  rejoue, un vainqueur contraire au score) est affiché tel qu'il est écrit ;
- **une image par état** : le départ, puis l'état après chaque tour. Les images sont empilées au même endroit et une
  seule est visible ;
- **l'animation est une règle CSS** : chaque image est visible pendant un pas (`@keyframes` sur `visibility`), avec
  un retard proportionnel à son rang. Une case à cocher la met en pause ;
- **le tour par tour passe par l'adresse de la page** : chaque image a une ancre (`#t41`) et deux liens, « précédent »
  et « suivant ». Quand une ancre est visée (`:target`), l'animation s'arrête et cette image seule est montrée ;
- **le plateau est un SVG en unités de case** : un mur en `(4, 1)` s'écrit `x="4" y="1"`. La page ne fait aucun calcul
  sur les nombres du journal, donc un journal aux nombres absurdes ne peut ni déborder ni boucler ;
- **le quadrillage est un motif SVG**, pas une boucle sur les cases : une largeur de 10^18 ne coûte rien ;
- **à côté du plateau, ce que le journal dit du tour** : pour chaque agent, énergie, charge, case, action et son
  issue, gaz, faute, trace.

Ce que l'assistant signale comme à vérifier, et pas seulement à croire :

- **il ne voit pas la page.** Les tests Rust lisent du texte ; ils ne prouvent pas que le plateau est lisible. Il
  faut l'ouvrir dans deux navigateurs, et nous devons la regarder nous-mêmes ;
- l'arrêt de l'animation quand une ancre est visée demande le sélecteur `:has()`, que les navigateurs d'avant 2023
  n'ont pas ;
- sans script, « reprendre la lecture » repart du premier tour, pas du tour affiché ;
- le nom d'une direction (`MOVE 1` : est) est la seule chose que la page sait des règles (E.2). C'est une étiquette,
  pas un calcul, mais elle deviendrait fausse si l'annexe changeait.

Stratégie de test proposée : des tests sur le texte produit (une image par état, liens de proche en proche, journal
impossible affiché tel quel, aucune balise `script`, aucun gestionnaire d'événement, aucune adresse externe, balises
bien fermées, sortie identique d'un appel à l'autre, nombres extrêmes), un test sur un vrai match joué par `arena`,
un test de la commande, puis une capture d'écran dans Chrome et Firefox, regardée.

L'assistant a ensuite écrit la crate `replay` (`src/lib.rs`, 330 lignes, et `src/style.css`, 90 lignes), la commande
`palestre replay` et une étape de `scripts/demo.sh`, qui écrit `target/demo/rejeu.html`. Aucune dépendance n'est
ajoutée : `Cargo.lock` ne gagne que la crate elle-même.

**Ce que la page est devenue, au-delà de la proposition :**

- **une image de plus, pour l'état final.** Le journal a un champ `final_state`, distinct de l'état après le dernier
  tour : la proposition ne le montrait pas. La lecture finit sur cette image, qui annonce le vainqueur, et y reste ;
- **une frise**, un trait cliquable par image, rouge si un agent a fauté à ce tour, orange si une action a été
  refusée. Elle n'était pas dans la proposition : elle sert à aller droit à un tour ;
- **la trace est coupée à 16 valeurs** par agent et par tour, le reste est compté (« … et 24 autres »). Un tour peut
  tracer des milliers de valeurs : sans cette coupe, la taille de la page ne serait pas bornée ;
- **`--step-ms`** règle la durée d'une image (400 ms par défaut). La vitesse ne se change pas dans la page ;
- **le numéro d'un tour est celui du journal**, pas le rang de l'image ; une entrée de tour dont l'agent manque dans
  l'état est montrée à part (« absent de l'état »), et deux entrées du même agent sont montrées toutes les deux.

**Les tests Rust** (11 dans `crates/replay/tests/render.rs`, 2 dans `crates/palestre/tests/cli_replay.rs`) lisent la
page comme du texte : une image par état, journal impossible affiché tel quel, aucun script ni gestionnaire
d'événement ni adresse externe, balises fermées, même page pour le même journal, liens de proche en proche, fautes,
refus et traces, nombres extrêmes (largeur de 2^63 − 1), et le vrai match de la démonstration état par état.

Sept erreurs glissées exprès dans `lib.rs`, une à la fois, font chacune échouer au moins un test : dessiner les
agents depuis l'état de départ, oublier l'image finale, ne pas marquer les fautes dans la frise, écrire une balise
`script`, écrire un attribut `onchange`, écrire la trace en entier, dessiner le quadrillage case par case.

**Ces tests ne voient pas la feuille de style.** Retirer la règle qui arrête la lecture quand une image est visée ne
fait échouer aucun test Rust. La page a donc été ouverte dans Chrome 158 et Firefox 162, sans fenêtre, par un script
qui clique et relit quelle image est visible. Quatorze vérifications, toutes justes dans les deux navigateurs :

- la lecture montre une seule image à la fois et avance d'une image par pas ; elle finit sur l'état final et y reste ;
- la case « pause » fige l'image ; la décocher reprend au même endroit ;
- « suivant », « précédent », « départ », « fin » et un trait de la frise montrent la bonne image, seule, et la
  lecture ne repart pas ;
- « lecture depuis le début » repart du départ ;
- viser une image ne fait pas défiler l'en-tête hors de la fenêtre ;
- la page ne contient aucune balise `script`.

La même règle retirée fait échouer sept de ces vérifications. Des captures d'écran ont été regardées par l'assistant :
un tour avec une faute, un refus, un agent mort, un agent sur une ressource, une fenêtre étroite, un journal de 500
tours.

**Tailles mesurées :** 162 491 octets pour le match de la démonstration (100 tours), dont 4515 pour le style ;
780 037 octets pour un journal de 500 tours, écrits en moins de 10 ms.

Quatre défauts de la première version, que les tests Rust ne voyaient pas, trouvés en regardant les captures :

- **viser une image faisait défiler la page jusqu'à elle** : dans une fenêtre plus basse que la page, la frise et
  les liens sortaient de l'écran à chaque clic. L'assistant ne l'a vu qu'en prenant une capture dans une fenêtre de
  420 pixels de haut ; ses premières captures, dans une grande fenêtre, étaient bonnes. Corrigé par une règle
  (`scroll-margin-top`), et ajouté aux vérifications ;
- dans un journal de 500 tours, un trait de la frise fait deux pixels : une faute s'y voyait à peine. Un trait marqué
  en garde maintenant trois ;
- le plateau n'avait de bord ni à droite ni en bas, et la frise sans faute ressemblait à une barre vide ;
- un agent sur une ressource en cachait la quantité : elle est maintenant écrite dans le coin de la case.

Les limites :

- **le script qui clique dans le navigateur est du JavaScript** (Node pilote le navigateur). Le sujet n'en veut pas :
  il n'est pas dans le dépôt. La CI ne rejoue donc pas ces quatorze vérifications, et un changement de `style.css`
  se vérifie à la main, en ouvrant la page ;
- il faut un navigateur qui connaît `:has()` (2023 ou plus récent). Safari n'a pas été essayé ;
- « lecture depuis le début » repart toujours du départ ; pas de clavier, pas de réglage de vitesse dans la page ;
- la page nomme les agents par leur numéro : le journal ne contient pas le nom de leurs fichiers ;
- deux agents sur la même case se recouvrent, et un agent hors du plateau n'est pas dessiné (sa case reste écrite
  dans sa fiche) ;
- la position d'un agent saute d'une case à l'autre : le déplacement n'est pas animé ;
- le nom des directions (E.2) est écrit en dur dans `lib.rs`.

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-23 — proposée.
