# Fuzzing du cœur

Chaque parseur du cœur qui lit des octets venus de l'extérieur a ici une cible de fuzzing. Un relais reçoit des paquets de n'importe qui. Un parseur qui panique, boucle ou alloue selon un champ lu ferait tomber le service.

L'outil est [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (libFuzzer). Les cibles tournent avec le Rust stable de `core/rust-toolchain.toml`. Elles tournent sans sanitizer : le cœur interdit `unsafe`.

## Organisation

- `Cargo.toml` : un workspace à part avec son `Cargo.lock`. `libfuzzer-sys` n'entre ni dans le `Cargo.lock` du cœur ni dans ses tests.
- `src/lib.rs` : une propriété par cible et la liste `TARGETS`.
- `src/seeds.rs` : les graines de chaque cible.
- `fuzz_targets/` : une cible par fichier. Elle appelle seulement sa fonction de `src/lib.rs`.
- `examples/seeds.rs` : écrit les graines dans `corpus/<cible>/` et liste les cibles.
- `tests/replay.rs` : rejoue graines et régressions avec `cargo test`.
- `regressions/<cible>/` : les entrées qui ont fait tomber une cible. Ce sont les seules entrées commitées.
- `run.sh` : lance les cibles avec les options de la CI.

## Propriétés

Chaque cible vérifie au moins ceci :

- **Pas de panique.** Les cibles sont construites avec `debug-assertions` et `overflow-checks`. Un dépassement d'entier compte comme un crash.
- **Lecture stricte.** Si la lecture d'une entrée réussit, l'écriture redonne exactement ces octets.
- **Temps borné.** `-timeout=1` : une entrée prend au plus 1 s.
- **Mémoire bornée.** Toute allocation de plus de 1 Mio interrompt la cible (`LimitedAllocator` dans `src/lib.rs`). L'option `-malloc_limit_mb` de libFuzzer ne voit rien sans sanitizer. `-rss_limit_mb=512` borne le processus entier.
- **Oracle tiré de la spécification** quand une règle se vérifie hors du parseur. La cible recopie la règle de `docs/PROTOCOL.md`. Elle n'appelle jamais les contrôles du parseur.

Les cibles n'appellent ni l'horloge ni le générateur aléatoire. Une entrée donne donc toujours le même résultat.

| Cible | Parseur | En plus |
|---|---|---|
| `contact_card_bytes` | `ContactCard::from_bytes` | Taille et version de la carte. Aller-retour par le lien. |
| `contact_card_link` | `ContactCard::from_link` | Un seul lien par carte : base64url canonique et préfixe exact. |
| `packet_header` | `Header::from_bytes` et `Packet::from_bytes` | Accepté si et seulement si la taille et la version sont bonnes. Données associées. TTL jamais sous 0. |
| `plaintext` | `EnvelopePlaintext::from_bytes` | Mêmes acceptations et même première règle violée que `docs/PROTOCOL.md` §3.3. |

## Lancer une cible

Une fois, depuis n'importe où :

```
cargo install cargo-fuzz --version 0.13.2 --locked
```

Puis, depuis la racine du dépôt :

```
core/fuzz/run.sh 60
core/fuzz/run.sh 600 plaintext
```

Le premier argument est la durée par cible en secondes. Les suivants restreignent les cibles. Le script écrit d'abord les graines dans `core/fuzz/corpus/`. Les graines viennent des vecteurs de `docs/vectors/` et de cartes de contact faites avec des clés fixes.

Rejouer graines et régressions sans libFuzzer :

```
cd core/fuzz
cargo test --no-default-features
```

## Un crash

libFuzzer s'arrête au premier crash. Il écrit l'entrée dans `core/fuzz/artifacts/<cible>/`. En CI, ce dossier part en artefact gardé 7 jours.

1. Rejouer, depuis `core/` :
   ```
   cargo fuzz run --sanitizer none <cible> fuzz/artifacts/<cible>/<fichier>
   ```
2. Minimiser :
   ```
   cargo fuzz tmin --sanitizer none <cible> fuzz/artifacts/<cible>/<fichier>
   ```
3. Corriger le parseur dans `samare-core`. Si le bug dit quelque chose du format, ajouter aussi un test unitaire lisible dans le cœur.
4. Copier l'entrée minimisée dans `core/fuzz/regressions/<cible>/`. Son nom décrit le bug, par exemple `padding-index-overflow`. `cargo test` la rejoue ensuite à chaque PR.

Le correctif et la régression font deux commits : `fix(core)` ou `fix(protocol)` pour le correctif, `test(core)` pour la régression.

## Ajouter une cible

1. Écrire la propriété dans `src/lib.rs` et l'ajouter à `TARGETS` avec son `-max_len`.
2. Créer `fuzz_targets/<cible>.rs` sur le modèle des autres et sa section `[[bin]]` dans `Cargo.toml`.
3. Ajouter ses graines dans `src/seeds.rs`. Les vecteurs d'un nouveau format entrent ainsi dans les graines.

`cargo test` vérifie que `TARGETS`, `fuzz_targets/` et `regressions/` nomment les mêmes cibles. Les deux workflows lisent la liste des cibles dans `TARGETS`.

## CI

- **À chaque PR** (job `fuzz` de `ci.yml`) : fmt, clippy et rejeu des graines et des régressions. Si la PR touche `core/`, `docs/vectors/` ou `ci.yml` : 60 s par cible.
- **Chaque nuit** (`fuzz-nightly.yml`) : 10 min par cible. Le corpus de travail de chaque cible reste dans le cache d'Actions d'une nuit à l'autre.
- cargo-deny vérifie aussi ce workspace avec `core/deny.toml`.

## Dépendances

Dependabot suit `core/fuzz` à part. Une mise à jour du cœur qui relève la version minimale d'une dépendance casse alors `--locked` ici. Il suffit de la reporter :

```
cd core/fuzz
cargo update -p <crate>
```
