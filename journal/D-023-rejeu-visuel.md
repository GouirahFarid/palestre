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

Ce que nous en avons vérifié : *à rédiger.*

## 4. Ce que nous avons décidé, et pourquoi

*À rédiger.*

## 5. Ce qui nous ferait changer d'avis

*À rédiger.*

## Historique

- 2026-12-23 — proposée.
