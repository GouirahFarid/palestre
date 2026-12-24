# D-017 — `palestre exec --in/--out` : le codage texte à côté des trames binaires

- **Identifiant :** D-017
- **Date :** 2026-12-22
- **Auteurs :** Farid GOUIRAH
- **Statut :** adoptée
- **Commits concernés :** `58ac64d` (proposition), `d468b19` (canal texte et `exec --in/--out`), `09dfdcf` (documentation, D-008 révisée)

## 1. Contexte

Le sujet a changé le 2 décembre (commit `686899d` du dépôt du sujet, fusionné chez nous le 22 décembre) : `palestre
exec` a maintenant deux formes, `--listen <adresse>` et `--in <chemin> --out <chemin>`. La seconde sert une seule
connexion à travers deux fichiers ou tubes nommés, et chaque message y tient sur une ligne `NOM JSON` (K.0, K.2). Les
messages et la machine d'états de K.4 sont les mêmes ; seuls le transport et le codage changent. `SUBMIT` est le seul
message qui change de forme : une chaîne JSON qui porte le `.pbc` en hexadécimal.

Une implémentation doit fournir au moins une des deux formes, et nous avons déjà la première (D-007, D-008). Mais deux
groupes n'interopèrent que s'ils partagent une forme, et le script `scripts/demo-exec.py` du sujet rejoue le corpus
sous l'une ou l'autre. Aujourd'hui, `palestre exec --in a --out b` s'arrête sur une erreur d'arguments.

Notre serveur est écrit pour un seul flux : `handle_connection<S: Read + Write>` appelle directement `read_frame` et
`write_frame` (`crates/exec/src/server.rs`). Le mode fichiers a deux flux, un pour lire et un pour écrire, et un autre
cadrage.

## 2. Options envisagées

### Option A — ne rien faire
La forme `--listen` suffit pour être conforme. Compromis : aucun travail, mais aucune interopérabilité avec un groupe
qui n'aurait que la forme fichiers, et le script du sujet ne peut nous éprouver que par TCP.

### Option B — un trait pour le canal, deux implémentations
Un trait à deux méthodes, recevoir un message et en envoyer un, implémenté par le canal binaire (un flux, les trames
de K.2) et par le canal texte (un lecteur, un écrivain, les lignes de K.2). La machine d'états de la connexion devient
générique sur ce trait et ne change pas. Le canal texte rend à la couche du dessus les octets bruts du `.pbc`, déjà
sortis de l'hexadécimal : au-dessus du canal, un `SUBMIT` est le même dans les deux formes. Compromis : un trait de
plus à expliquer, et la signature de `handle_connection` change.

### Option C — une énumération `Binaire | Texte` et un `match`
Pas de trait : `receive` et `send` font un `match` sur le codage. Compromis : les deux formes sont un ensemble fermé,
ce qu'une énumération dit bien. Mais le canal texte doit garder un tampon de lecture d'un message à l'autre, et ses
deux flux n'ont pas le même type que le flux unique de TCP : l'énumération porterait deux structures différentes, et
chaque fonction du serveur ferait le même `match`.

### Option D — un traducteur devant le serveur existant
Un fil d'exécution qui lit les lignes, les traduit en trames binaires et les passe au serveur actuel par un tube en
mémoire. Compromis : le serveur ne change pas du tout, mais il faut un fil et un tube de plus, et une ligne mal formée
doit devenir un `bad_frame` que seul le serveur sait écrire.

## 3. Ce que l'assistant IA a proposé

L'option B, avec ces choix :

- un trait `Channel` : `recv(&mut self) -> Result<Frame, FrameError>` et
  `send(&mut self, kind: FrameType, payload: &[u8]) -> io::Result<()>`. `Frame` et `FrameType` restent ceux de
  `frame.rs` ; le nom d'un message en texte se lit dans la même table que son octet de type ;
- `BinaryChannel<S: Read + Write>` enveloppe `read_frame` et `write_frame`, sans les changer. `handle_connection` garde
  une entrée pour un flux unique, pour que les tests du serveur et la cible de fuzzing `connection` ne changent pas ;
- `TextChannel<R: Read, W: Write>` lit une ligne à la fois, bornée à `196678` octets saut de ligne compris, sans lire
  au-delà de la borne (K.2). Un `\r` avant le `\n` est toléré ;
- les erreurs de ligne deviennent des `FrameError` : nom inconnu, espace manquante, `SUBMIT` qui n'est pas une chaîne
  JSON d'hexadécimal valide (longueur impaire comprise), ligne trop longue. Le serveur répond `bad_frame` et ferme,
  comme pour un type de trame inconnu. Une ligne vide est une ligne sans espace : `bad_frame`. Un flux qui s'arrête au
  milieu d'une ligne, ou entre deux lignes, ferme la connexion sans `ERROR` (K.8) ;
- un nom valide mais interdit dans l'état courant (un `READY` envoyé par le client) reste l'affaire de la machine
  d'états : `unexpected_message`, comme en binaire ;
- le JSON émis est le même, octet pour octet, que la charge utile d'une trame binaire (D-007) : compact, donc sans
  saut de ligne. L'hexadécimal est accepté dans les deux casses ; nous n'en émettons pas, puisque seul le client envoie
  `SUBMIT` ;
- `palestre exec --in <in> --out <out>` ouvre `<in>` en lecture d'abord, puis `<out>` en écriture avec
  `OpenOptions::new().write(true).create(true).truncate(false)` : c'est l'ordre normatif de K.0, qui évite
  l'interblocage sur des tubes nommés. `--listen` et `--in`/`--out` s'excluent, et il faut l'un ou l'autre ;
- le processus sert une connexion puis se termine : code de sortie 0 si la connexion s'est finie par la fin du flux ou
  par une `ERROR` envoyée, 1 si un fichier ne s'ouvre pas ou si une écriture échoue ;
- pas de délai de lecture dans cette forme : `std::fs::File` n'en a pas. Un client muet ne bloque que son propre
  processus, donc personne d'autre. D-008 est annotée sur ce point ;
- pas de client texte de notre côté pour l'instant : pour éprouver le binaire d'un autre groupe sous cette forme,
  `scripts/demo-exec.py --palestre <leur binaire>` le fait déjà.

Les tests proposés :

- le canal texte seul, en mémoire : un aller-retour par type de message, `SUBMIT` en hexadécimal des deux casses, `\r\n`,
  et chaque ligne mal formée de la liste ci-dessus ;
- le serveur à travers le canal texte, en mémoire : les mêmes scénarios que `tests/server.rs` pour l'accueil, un
  `EXEC` avec rappels, `bad_frame` sur une ligne mal formée, fermeture sans `ERROR` sur une ligne coupée ;
- l'équivalence des deux formes : pour chaque exécution du corpus public, la suite des charges JSON échangées en texte
  est identique à celle des trames binaires ;
- la ligne de commande avec deux fichiers ordinaires : les lignes du client sont écrites d'avance dans `--in`, réponses
  aux rappels comprises, et `--out` doit contenir le transcript attendu ;
- en CI, `python3 scripts/demo-exec.py --mode fifo check corpus/`, avec de vrais tubes nommés.

L'assistant a ensuite écrit le code (`crates/exec/src/channel.rs`, `text.rs`, `server.rs`, et la sous-commande dans
`crates/palestre/src/main.rs`) et les tests. Quatre écarts à cette proposition, et deux erreurs de sa part :

- le canal texte sait aussi émettre un `SUBMIT`, en hexadécimal minuscule, alors que la proposition disait que nous
  n'en émettions pas. Sans cela le canal ne servait que dans un sens, et le test d'équivalence ne pouvait pas écrire
  les lignes d'un client avec le même code que le serveur ;
- « sans lire au-delà de la borne » est tenu pour ce qui est accumulé, pas pour ce qui est lu dans le fichier : la
  ligne passe par un `BufReader`, limité par `take(borne)`. Une ligne trop longue n'occupe jamais plus que la borne en
  mémoire, mais le tampon du `BufReader` peut avoir pris jusqu'à 8 Kio de plus dans le fichier. Lire octet par octet
  l'éviterait, au prix d'un appel système par octet ;
- `FrameType::ALL` devient publique, et `FrameType::name` remplace la fonction du serveur qui tirait le nom d'un
  message de son `Debug` mis en majuscules : le nom est maintenant normatif (K.2), il ne peut plus dépendre du nom
  d'une variante Rust ;
- `FrameError` gagne deux variantes, `LineTooLong` et `Malformed`, que le serveur traite comme `UnknownType` et
  `TooLong` : `bad_frame`, puis fermeture ;
- première erreur : sa première version de `text.rs` utilisait `Vec::pop_if`, `slice::as_chunks` et
  `slice::split_once`, plus récentes que le Rust 1.85 que le workspace déclare. Elle compilait avec le Rust 1.100
  installé, donc aucun test ne l'aurait vu. Il l'a réécrite avec `last`, `pop`, `splitn` et `chunks_exact`, puis a
  vérifié avec `cargo +1.85 check --workspace --all-targets` ;
- seconde erreur : dans le test de la ligne de commande, il a écrit à la main l'hexadécimal d'un `.pbc` en oubliant
  l'octet de version. Le serveur a répondu `bad_program` (« version 0 non gérée »), le test a échoué, et l'en-tête a
  été corrigé d'après A.1.

Ce que l'assistant a lancé, et ses résultats : `cargo test --workspace` passe (292 tests, soit 22 de plus : 16 dans
`crates/exec/tests/text.rs`, 2 dans `crates/corpus/tests/text.rs`, 4 dans `crates/palestre/tests/cli_exec.rs`),
`cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --check` aussi. Le script du sujet donne
`65/65 conform` sous les deux formes (`--mode tcp` et `--mode fifo`, avec de vrais tubes nommés), et la CI lance
maintenant les deux. Les tests du serveur binaire et la cible de fuzzing `connection` n'ont pas changé :
`handle_connection` garde sa signature. Aucune campagne de fuzzing n'a été faite sur le canal texte.

Ce que nous en avons vérifié, le 24 décembre sur `master` (`5caadb7`), en relançant les commandes avec l'assistant :
les 16 tests de `crates/exec/tests/text.rs`, les 2 de `crates/corpus/tests/text.rs` et les 6 de
`crates/palestre/tests/cli_exec.rs` passent. Le `demo-exec.py` du sujet donne 65/65 sur le corpus public et 7/7 sur
`interop/`, en `--mode tcp` comme en `--mode fifo`, avec de vrais tubes nommés.

## 4. Ce que nous avons décidé, et pourquoi

Nous retenons l'option B : un trait `Channel` à deux méthodes, `recv` et `send`, avec un canal binaire et un canal
texte. La machine d'états du serveur, `handle_channel`, est générique sur ce trait et n'est écrite qu'une fois.

C'est la coupe que fait la spec elle-même : K.0 et K.2 disent que les messages et la machine d'états sont les mêmes
dans les deux formes, et que seuls le transport et le codage changent. Le trait met la frontière au même endroit.
Au-dessus du canal, un `SUBMIT` est le même dans les deux formes : le canal texte rend les octets du `.pbc`, déjà
sortis de l'hexadécimal.

Les trois autres options ont chacune un défaut qui nous gêne. Ne rien faire (A) nous laissait conformes, mais sans
moyen d'échanger avec un groupe qui n'a que la forme fichiers, et le script du sujet ne nous éprouvait que par TCP.
Avec une énumération (C), chaque fonction du serveur referait le même `match`. Le traducteur (D) demandait un fil et
un tube de plus devant un serveur que D-008 a voulu séquentiel et simple.

`handle_connection` garde sa signature : les tests du serveur binaire et la cible de fuzzing `connection` n'ont pas
changé, et c'est ce qui nous rassure sur l'ancienne forme.

Ce qui prouve la nouvelle : `text_and_binary_carry_the_same_messages_on_the_public_corpus`
(`crates/corpus/tests/text.rs`) compare les deux formes sur chaque exécution du corpus public ; les 16 tests de
`crates/exec/tests/text.rs` couvrent le canal seul et chaque ligne mal formée ; et la CI lance
`demo-exec.py --mode fifo` sur de vrais tubes nommés, avec le lecteur du sujet et non le nôtre.

Nous en acceptons les limites :

- pas de délai de lecture dans la forme fichiers : un client muet bloque son propre processus, et personne d'autre ;
- une ligne trop longue ne dépasse jamais la borne en mémoire, mais le `BufReader` peut avoir lu jusqu'à 8 Kio de plus
  dans le fichier ;
- aucune campagne de fuzzing sur le canal texte ;
- pas de client texte de notre côté.

## 5. Ce qui nous ferait changer d'avis

Un troisième transport, ou un codage qui change la machine d'états et pas seulement la forme des messages : le trait à
deux méthodes ne suffirait plus. Ou, à l'inverse, un jury ou un coéquipier qui trouve le trait plus difficile à
suivre que deux `match` : on reviendrait à l'option C.

## Historique

- 2026-12-22 — proposée.
- 2026-12-24 — adoptée. Section 4 rédigée avec l'assistant, à partir de ce que la section 3 a mesuré.
- 2026-12-24 — vérifications relancées sur `master` et consignées en fin de section 3.
