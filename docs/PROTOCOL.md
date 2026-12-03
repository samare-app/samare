# Protocole de Samare

> Version 1 du format. Ce document est en cours d'écriture. Il décrit les paquets qui circulent dans le maillage et doit suffire pour écrire une autre implémentation. Les vecteurs de test de `docs/vectors/` fixent chaque format octet par octet. Le code de référence est dans `core/samare-core/src/packet/`.

## 1. Conventions

- `‖` concatène deux suites d'octets.
- Les tailles sont en octets.
- Les entiers sont non signés et écrits en gros-boutiste : l'octet de poids fort vient en premier.
- `floor` arrondit vers le bas. `ceil` arrondit vers le haut.
- Tout tirage aléatoire vient du générateur aléatoire du système.
- Une donnée refusée est jetée en entier. Rien ne la corrige ni ne la complète.
- Dans les vecteurs, les suites d'octets sont en hexadécimal minuscule.
- Tout changement du format incrémente la version.

## 2. Paquet

Tous les paquets font 480 octets. Ils se ressemblent tous : un en-tête en clair de 30 octets puis un corps chiffré que les relais ne savent pas lire.

| Position | Champ | Taille | Contenu |
|---|---|---|---|
| 0 | version | 1 | `1` |
| 1 | TTL | 1 | sauts restants |
| 2 | fenêtre | 4 | numéro de la fenêtre d'envoi |
| 6 | identifiant | 16 | aléatoire |
| 22 | étiquette | 8 | étiquette du destinataire |
| 30 | corps | 450 | enveloppe chiffrée |

Lecture d'un paquet :

1. Une longueur autre que 480 est refusée.
2. Une version autre que 1 est refusée.
3. Les autres champs acceptent toutes les valeurs.

### 2.1 TTL

Le TTL compte les sauts restants. C'est le seul champ qu'un relais modifie. Un relais le diminue de 1. Un TTL à 0 ne se diminue plus. Un paquet de TTL 0 reste lisible par son destinataire. La plage de départ et la règle de relais seront décrites avec le routage.

### 2.2 Fenêtre

Le temps est découpé en fenêtres de 15 minutes depuis le 1er janvier 1970 à minuit UTC. Le champ porte le numéro de la fenêtre d'envoi :

```
w = floor((t − r) / 900)
```

- `t` est l'heure de l'envoi en secondes Unix UTC.
- `r` est un décalage tiré uniformément entre 0 et 899 secondes.
- Si `t` est plus petit que `r`, alors `w` vaut 0.

Le décalage se tire une fois par message. Tous les fragments d'un message portent donc la même fenêtre. Un fragment renvoyé plus tard tire un nouveau décalage.

Le numéro sert deux choses. Les relais comptent l'âge d'un paquet depuis son envoi. Le destinataire sait quelle étiquette tester. Le décalage brouille l'instant exact de l'envoi. Il ne doit pas se tirer par fragment. Les fragments d'un message partent ensemble et la part de ceux tombés dans la fenêtre précédente trahirait l'heure d'envoi.

### 2.3 Identifiant

L'identifiant est fait de 16 octets aléatoires tirés pour chaque paquet. Un fragment renvoyé reçoit un nouvel identifiant. L'identifiant sert à la déduplication. Il entre aussi dans le nonce de l'enveloppe.

### 2.4 Étiquette

L'étiquette permet au destinataire de reconnaître ses paquets. Son calcul sera décrit avec l'enveloppe.

### 2.5 Données associées

Les données associées de l'enveloppe sont l'en-tête sans le TTL :

```
version ‖ fenêtre ‖ identifiant ‖ étiquette        (29 octets)
```

L'enveloppe les authentifie. Le TTL en est exclu pour que les relais puissent le changer.

### 2.6 Corps

Le corps fait 450 octets : 434 octets chiffrés puis 16 octets d'authentification. Le chiffrement sera décrit avec l'enveloppe. Une fois déchiffré, le corps donne le contenu clair de la section 3.

## 3. Contenu clair de l'enveloppe

Chaque paquet entre deux contacts porte un fragment d'un message. Le contenu clair fait 434 octets.

| Position | Champ | Taille | Contenu |
|---|---|---|---|
| 0 | type | 1 | section 3.1 |
| 1 | identifiant du message | 8 | aléatoire et commun aux fragments |
| 9 | numéro du fragment | 1 | de 0 à n − 1 |
| 10 | k | 1 | nombre de fragments de données |
| 11 | n | 1 | nombre total de fragments |
| 12 | longueur du message | 3 | `L` |
| 15 | données | 419 | octets du fragment |

### 3.1 Types

Une seule table de types sert à tous les contenus clairs.

| Valeur | Type | Dans une enveloppe entre contacts |
|---|---|---|
| `0x00` | aucun | refusé |
| `0x01` | message Olm ordinaire | accepté |
| `0x02` | message Olm initial (pre-key) | accepté |
| `0x03` | message Megolm, réservé aux groupes | refusé pour l'instant |
| `0x04` | demande de contact | refusé |
| `0x05` à `0xff` | inconnus | refusés |

Un message Olm est la sortie de `vodozemac`. Il est transporté comme une suite d'octets opaque. Les accusés de réception sont des messages Olm ordinaires. La demande de contact a son propre corps chiffré. Elle n'entre jamais dans une enveloppe entre contacts.

### 3.2 Fragments

Un message de `L` octets se découpe en `k = max(1, ceil(L / 419))` fragments de données.

- Le fragment `i` porte les octets `i × 419` à `min(L, (i + 1) × 419) − 1` du message.
- Le dernier fragment de données est complété par des zéros jusqu'à 419 octets. Un message vide tient dans un seul fragment rempli de zéros.
- Les fragments `k` à `n − 1` portent la parité. Son calcul sera décrit avec la fragmentation.
- Un message d'un seul fragment n'a pas de parité : `n` vaut 1 quand `k` vaut 1.
- Tous les fragments d'un message ont le même type, le même identifiant, les mêmes `k` et `n` et la même longueur.

Le format accepte 255 fragments au plus. Un message y fait donc au plus 106 845 octets. L'appli se limite à 64 fragments de données. Ses messages font donc au plus 26 816 octets. Cette limite est une règle de l'appli. Elle peut changer sans changer la version. Le lecteur ne la vérifie pas.

### 3.3 Lecture

Un contenu clair est refusé dès qu'une de ces règles est violée. Elles sont vérifiées dans cet ordre :

| Ordre | Règle | Nom dans les vecteurs |
|---|---|---|
| 1 | la longueur est 434 | `length` |
| 2 | le type vaut `0x01` ou `0x02` | `type` |
| 3 | `1 ≤ k ≤ n` et `n = 1` quand `k = 1` | `fragment_counts` |
| 4 | le numéro est plus petit que `n` | `fragment_index` |
| 5 | `L ≤ k × 419` et `L > (k − 1) × 419` quand `k ≥ 2` | `message_length` |
| 6 | dans le fragment `k − 1`, les données après les `L − (k − 1) × 419` premiers octets sont nulles | `padding` |

La règle 5 impose que le message demande exactement `k` fragments. Pour `k = 1`, la longueur va de 0 à 419. La règle 6 ne porte que sur le dernier fragment de données. Les données des autres fragments ne sont pas contrôlées. Un contenu clair s'écrit avec les mêmes règles.

## 4. Vecteurs de test

`docs/vectors/packet-header.json` couvre les sections 2 et 3. Il a cinq listes :

- `windows` : une heure `unix_seconds`, un décalage `offset` et la fenêtre `window` qui en résulte ;
- `headers` : les champs d'un en-tête, ses 30 octets `header`, ses données associées `associated_data` et le TTL après un saut `ttl_after_decrement`. Ce dernier vaut `null` quand le TTL est déjà à 0 ;
- `invalid_headers` : un en-tête refusé et la cause du refus : `length` ou `version` ;
- `plaintexts` : les champs d'un contenu clair et ses 434 octets `plaintext`. Le champ `data` omet les zéros qui complètent le dernier fragment de données. Pour un fragment de parité il porte les 419 octets ;
- `invalid_plaintexts` : un contenu clair refusé et la première règle violée, nommée comme à la section 3.3.

Un test du cœur relit ce fichier et vérifie que le code écrit les mêmes octets. Un autre test, ignoré par défaut, le régénère quand le format change :

```
cd core
cargo test -p samare-core --test packet_vectors -- --ignored regenerate
```

## 5. À venir

Les sections suivantes compléteront ce document :

- le calcul de l'étiquette et le chiffrement de l'enveloppe ;
- la fragmentation et le calcul de la parité ;
- la demande de contact, premier paquet vers une personne dont on a le QR.
