# Architecture de Samare

Samare est une messagerie **sans internet et sans serveur** : les messages passent de téléphone en téléphone en Bluetooth, relayés par les autres utilisateurs. Elle est pensée pour les endroits où le réseau est saturé ou absent : festivals, montagne, métro, manifestations, coupures imposées.

Ce document décrit ce qui est choisi, et pourquoi.

## 1. Principes non négociables

1. **Aucune permission `INTERNET`** dans l'appli Android. N'importe qui peut le vérifier.
2. **Aucune localisation** : jamais demandée sur Android 12 et plus (`neverForLocation`). La seule exception est `ACCESS_FINE_LOCATION` limitée à `maxSdkVersion="30"`, car Android 8 à 11 l'imposent pour le scan Bluetooth.
3. **Aucune crypto maison** : uniquement des bibliothèques éprouvées et auditées.
4. **Les relais ne voient rien** : ni contenu, ni expéditeur, ni destinataire identifiable.
5. **Pas de numéro, pas d'e-mail, pas de compte** : l'identité est une paire de clés générée sur l'appareil.
6. **Transparence** : code ouvert, modèle de menace publié en langage simple (`docs/THREAT_MODEL.md`), état du maillage visible dans l'interface.

## 2. Fonctionnalités

### Cœur
- Identité locale (pseudo et paire de clés), sans inscription.
- Ajout de contact par **QR code** :
  - scan caméra en personne : contact marqué **vérifié** ;
  - import d'un QR depuis une image (sélecteur de photos, ou partage depuis une autre appli) : contact non vérifié ;
  - vérification ultérieure par scan mutuel en personne.
- **Alerte de changement de clé** d'un contact.
- Discussions 1:1 chiffrées de bout en bout.
- **Groupes** rejoignables en un scan de QR, avec option **éphémère** (expiration automatique).

### Usages
- **Talkie** : messages vocaux courts en appui long, lecture automatique dans un groupe quand des écouteurs sont branchés.
- **Statut « je vais bien » / SOS** envoyé aux contacts en un geste.
- **Retrouver ses amis** : mode « chaud / froid » d'après la force du signal Bluetooth, qui marche sur tous les téléphones.
- **Maillage lisible** : nombre de relais à portée, état de chaque message (*envoyé → relayé → livré*), impact sur la batterie.

### Sécurité pour les usages sensibles
- Base de données locale chiffrée, déverrouillée par code.
- **Mode discret** : icône et nom neutres. Il protège d'un coup d'œil, pas d'une fouille ni d'un scanner Bluetooth.
- **Maillage coupé** : un interrupteur arrête toute émission Bluetooth.
- **Code leurre** ouvrant un profil vide.
- **Effacement rapide**.

### Événements
- **Groupe officiel d'un événement** : annonces signées par la clé de l'organisateur, lecture seule pour les participants. Aucun accusé de livraison ni de lecture ne remonte à l'organisateur, qui ne sait donc pas qui a rejoint.
- **SOS vers l'équipe sécurité ou prévention** de l'événement, à l'initiative de l'utilisateur, avec le contenu qu'il choisit.
- **Point de rendez-vous** posé à la main dans un groupe (« scène B, bar de gauche »), sans position GPS.

## 3. Pile technique

```
┌───────────────────────────────────────────────┐
│  Interface : Flutter (Dart)                   │
│  une seule appli pour Android et iOS          │
├───────────────────────────────────────────────┤
│  Transport natif                              │
│  Android (Kotlin) : BLE (central +            │
│            périphérique), foreground service  │
│  iOS (Swift) : CoreBluetooth + arrière-plan   │
├───────────────────────────────────────────────┤
│  Cœur partagé en Rust                         │
│  UniFFI (Kotlin, Swift) · flutter_rust_bridge │
│  (Dart)                                       │
│  identité · contacts · crypto · paquets ·     │
│  routage · stockage · logique des groupes     │
└───────────────────────────────────────────────┘
```

- **Interface en Flutter** : une seule interface pour Android et iOS. Flutter dessine lui-même l'écran, le design est donc identique sur les deux plateformes. En contrepartie, l'appli pèse environ 5 à 10 Mo de plus.
- **Cœur en Rust** : les bibliothèques de crypto auditées retenues (`vodozemac`, `snow`) sont en Rust, et le cœur se teste sans téléphone, dans un simulateur de maillage.
- **Transport natif** (Kotlin, Swift) : aucun paquet Flutter ne gère les deux rôles Bluetooth (central et périphérique) ni le fonctionnement en arrière-plan.

**Le relais ne passe jamais par Dart.** La boucle de maillage vit dans le service natif et le cœur Rust, pour continuer de tourner quand l'interface est fermée. L'interface Flutter n'est qu'une vue sur le cœur. La même bibliothèque Rust est appelée depuis le service (UniFFI) et depuis Dart (`flutter_rust_bridge`), dans le même processus.

Le transport ne fait que pousser et recevoir des octets ; toute la logique vit dans le cœur. Les notifications, widgets d'écran d'accueil et Live Activities iOS, hors de portée de Flutter, sont faits en natif.

**Protocole maison.** Les protocoles de maillage Bluetooth existants exposent l'expéditeur, le destinataire ou les membres des groupes à chaque relais, ce qui contredit le principe 4. Samare utilise donc son propre protocole, décrit ci-dessous et spécifié dans `docs/PROTOCOL.md`.

## 4. Identité et contacts

- **Clés** : l'identité est créée sur le téléphone. Elle tient en deux paires de clés des crates dalek : Ed25519 pour signer et X25519 pour l'accord de clés avec un contact. Deux identités sont la même personne seulement si leurs deux clés sont identiques.
- L'identité est distincte du compte Olm de `vodozemac`. Les étiquettes de destinataire et l'enveloppe demandent un secret partagé avec le contact avant toute session Olm. Or `vodozemac` ne permet pas un Diffie-Hellman direct avec sa clé Curve25519 privée.
- **QR de contact** : un lien `https://samare.app/c#…`. Scanné avec l'appareil photo par quelqu'un qui n'a pas Samare, il ouvre le site. Les données restent dans le fragment de l'URL. Un navigateur ne l'envoie jamais au serveur.
- Le fragment contient en base64url sans bourrage : la version (1 octet), la clé Ed25519 (32), la clé X25519 (32), la longueur du pseudo (1) et le pseudo en UTF-8 (1 à 64 octets). La lecture refuse toute version inconnue et tout octet en trop. Elle refuse aussi une clé qui n'est pas dans son encodage canonique. Une clé n'a donc qu'un encodage. Deux cartes aux octets différents ne portent jamais les mêmes clés. Le QR ne porte aucune clé Olm : la version permettra d'en ajouter avec les sessions chiffrées.
- Le QR n'est pas signé. Qui peut remplacer un QR peut le remplacer en entier. Un contact se vérifie en scannant son téléphone en personne ou en comparant le numéro de sécurité.
- **Pseudo** : 1 à 64 octets une fois les espaces du début et de la fin retirés. Les caractères de contrôle et les caractères invisibles de mise en forme sont refusés (espaces de largeur nulle, forçages du sens d'écriture). Ils permettraient de faire passer un pseudo pour un autre.
- **Numéro de sécurité** : 60 chiffres en 12 groupes de 5, sur le modèle de Signal. Chaque identité a une empreinte de 30 chiffres tirée des deux clés publiques par SHA-512 appliqué 5 200 fois. Les itérations rendent plus coûteuse la recherche d'une autre clé qui donnerait la même empreinte. Le numéro met bout à bout les deux empreintes en commençant par la plus petite. Les deux téléphones affichent donc le même numéro.
- Un lien et un numéro calculés sur des clés fixes servent de vecteur de test (`core/samare-core/src/contact_card.rs`). Une implémentation Python indépendante donne le même résultat.
- Les clés et le pseudo ne s'affichent jamais dans les traces de débogage.

## 5. Chiffrement

- **Lien entre voisins** : Noise (`snow`), qui chiffre le saut Bluetooth lui-même, en-tête compris. Clés jetables à chaque connexion (motif `NN`) : une clé fixe deviendrait un identifiant permanent, visible de tout voisin. Le lien ne protège que de l'écoute passive ; l'authentification est laissée au bout en bout.
- **Bout en bout 1:1** : double ratchet avec `vodozemac` (Olm), la bibliothèque Rust de Matrix, auditée et pensée pour l'asynchrone.
- **Groupes** : Megolm (`vodozemac`). MLS suppose un ordre de livraison qu'un réseau sans serveur ne garantit pas.
- **Enveloppe** : la sortie de `vodozemac` est chiffrée une seconde fois (AEAD de RustCrypto) avant d'entrer dans le paquet, sous une clé dérivée du secret partagé avec le contact ou du secret du groupe. Sans elle, un relais verrait la clé d'identité de l'expéditeur dans le premier message Olm, et la signature Ed25519 et le compteur de chaque message Megolm. Une signature se teste contre une liste de clés publiques connues et désigne alors son auteur.
- Pas de chiffrement post-quantique : Olm, Megolm et Noise reposent sur Curve25519 et Ed25519.

## 6. Format des paquets

- **Taille fixe**, ajustée au MTU Bluetooth, avec bourrage : tous les paquets se ressemblent. Les messages longs et les vocaux sont fragmentés.
- En-tête en clair minimal :
  - version ;
  - TTL (nombre de sauts restants), tiré au hasard dans une plage au départ : un voisin ne peut pas savoir s'il reçoit le paquet de son auteur ;
  - identifiant aléatoire du paquet (déduplication) ;
  - **étiquette de destinataire éphémère**.
- **Aucun expéditeur en clair.**
- Étiquette éphémère = HMAC(secret partagé, fenêtre de temps), tronquée. Elle change à chaque fenêtre ; seuls les deux contacts, ou les membres du groupe, savent la reconnaître.
- Les accusés de livraison sont chiffrés de bout en bout et voyagent comme des messages ordinaires.
- **Vecteurs de test octet par octet** (`docs/vectors/`), pour que les implémentations Android et iOS restent compatibles.

## 7. Routage

- **Inondation contrôlée** : chaque nœud retransmet à ses voisins, avec TTL et déduplication (filtre de Bloom tournant).
- **Stockage et retransmission** : cache local des paquets en transit, avec expiration et taille maximale, pour que les gens qui se déplacent portent les messages.
- **Anti-spam** : limite de débit par voisin, taille maximale, priorité aux paquets récents.
- **Limiter les retransmissions inutiles**, des idées reprises de Knit et réglées dans le simulateur :
  - délai aléatoire avant de relayer ;
  - abandon du relais quand le paquet a déjà été entendu de plusieurs voisins ;
  - pas de renvoi aux voisins dont le paquet vient ;
  - quota par conversation dans le cache, pour qu'un seul groupe ne le remplisse pas ;
  - expiration comptée depuis l'envoi, pas depuis la réception.
- « Relayé » signifie qu'au moins un voisin a accusé réception du paquet au niveau du lien.

## 8. Stockage

- SQLite chiffré (SQLCipher), clé aléatoire.
- Cette clé est chiffrée par une clé dérivée du code de l'utilisateur (Argon2id), puis par une clé du Keystore Android (StrongBox quand il existe) ou de la Secure Enclave d'iOS, qui ne sort jamais du matériel. Copier les fichiers ne suffit donc pas pour essayer tous les codes sur un ordinateur : chaque essai passe par le téléphone.
- Chaque installation crée deux bases de même taille, profil normal et profil leurre, que le code leurre serve ou non : l'existence de la seconde ne prouve rien.
- L'effacement rapide détruit la clé matérielle et la clé chiffrée, puis les fichiers.

## 9. Android

**Version minimale : Android 8 (`minSdk 26`)**, pour ne pas exclure les téléphones anciens, fréquents dans les contextes visés. Sur Android 8 à 11, le scan Bluetooth exige la permission de localisation et le service de localisation activé.

- Permissions :
  - `BLUETOOTH_SCAN` avec `android:usesPermissionFlags="neverForLocation"` ;
  - `BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT` ;
  - `ACCESS_FINE_LOCATION` avec `android:maxSdkVersion="30"` ;
  - `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_CONNECTED_DEVICE`, `POST_NOTIFICATIONS` ;
  - `CAMERA` (scan des QR), `RECORD_AUDIO` (talkie).
- **`INTERNET` est retirée explicitement** du manifeste (`tools:node="remove"`), au cas où une bibliothèque l'ajouterait. La CI vérifie l'APK release (section 12). Flutter ajoute `INTERNET` aux builds debug et profile pour le rechargement à chaud, elle n'est jamais dans une build release. Chaque paquet Flutter ajouté est vérifié (pas de polices téléchargées, par exemple).
- Service au premier plan de type `connectedDevice` pour le maillage en arrière-plan.
- Annonce Bluetooth : l'UUID de service de Samare y figure forcément, sinon les téléphones ne se trouveraient pas ; la présence de l'appli se détecte donc à proximité. Tout le reste de l'annonce change en même temps que l'adresse Bluetooth, pour qu'aucune donnée fixe ne permette de suivre un téléphone.
- Sauvegarde système désactivée (`allowBackup="false"`, et règles d'extraction qui excluent tout pour Android 12 et plus), vers le cloud comme vers un autre téléphone.
- `FLAG_SECURE` : pas de capture d'écran, appli masquée dans les applis récentes.
- Notifications sans contenu ni expéditeur par défaut.
- Champs de saisie sans apprentissage du clavier (`enableIMEPersonalizedLearning: false`), demande que certains claviers ignorent.
- QR : ZXing, qui marche hors-ligne et sans les services Google.
- Import d'image : sélecteur de photos du système (aucune permission de stockage) et réception du partage depuis une autre appli.
- Voix : Opus à bas débit (environ 6 à 8 kbit/s), durée plafonnée. L'encodeur Opus d'Android n'existe qu'à partir d'Android 10 : `libopus` est embarquée, dans le cœur Rust, pour servir aussi à iOS.
- Pas de demande d'exemption d'optimisation de la batterie ; l'appli guide l'utilisateur sur les téléphones dont le constructeur coupe les applis en arrière-plan.

## 10. iOS

En arrière-plan, iOS ne scanne que l'UUID de service, au ralenti. L'annonce passe dans une zone qu'Android ne lit pas sans décodage spécifique. Pour compenser :

- garder les connexions établies, qu'iOS maintient en arrière-plan ;
- restauration d'état CoreBluetooth ;
- un **mode actif** pour les événements (appli ouverte, écran sombre) ;
- les téléphones Android servent de colonne vertébrale du réseau ;
- au premier plan, l'iPhone n'annonce que l'UUID de service, et les autres lisent le reste par une caractéristique GATT.

L'interface indique clairement « relais limité en arrière-plan ».

## 11. Site web

Le site `samare.app` est un site statique, sans traceur : aucun cookie, aucun script, aucune ressource chargée depuis un autre site, aucune mesure d'audience.

- **Zola** : un seul binaire, sans dépendance à installer, version figée et vérifiée par somme de contrôle dans la CI. Gabarits maison, sans thème externe.
- **Polices Atkinson Hyperlegible Next et Mono**, hébergées sur le site lui-même (licence SIL OFL 1.1, fichiers de licence à côté des polices dans `site/static/fonts/`). Elles sont dessinées pour la lisibilité : les caractères qu'on confond souvent (I, l, 1, 0, O) se distinguent bien. Elles ne couvrent que l'alphabet latin : le cyrillique, le grec et les autres alphabets s'affichent dans la police du système. Le navigateur ne charge que les sous-ensembles dont la page a besoin, environ 140 Ko au plus.
- **Le modèle de menace** est copié depuis `docs/` à chaque construction (`scripts/build-site.sh`) : le site n'en garde jamais une version périmée.
- **Une carte de partage par page** (1200×630) pour les aperçus de lien sur Mastodon et ailleurs. `scripts/og-cards.py` la dessine à la construction à partir des balises Open Graph de la page, et **resvg** la convertit en PNG : un seul binaire, version figée et vérifiée par somme de contrôle dans la CI, comme Zola. Les polices des cartes, au format TTF que resvg sait lire, sont dans `site/og/fonts/` et ne sont pas servies aux visiteurs.
- **Hébergement : Codeberg Pages**, tenu par une association à but non lucratif. La CI construit le site et pousse le résultat sur la branche `pages` d'un dépôt Codeberg, que le serveur récupère. Les visiteurs ne passent jamais par GitHub.
- Une politique de sécurité du contenu (`site/static/_headers`) interdit au navigateur de charger quoi que ce soit d'ailleurs.
- La CI vérifie le site construit : aucun script ni aucune ressource d'un autre domaine (section 12).
- On suit le projet sur Mastodon ou par le flux Atom, sans liste d'e-mails.

## 12. Intégration continue

La CI fait vérifier les principes non négociables par la machine. Elle tourne sur chaque PR, sur `main` et chaque lundi : une faille publiée ou un outil cassé se voit sans attendre un push.

- **Cœur Rust** : `rustfmt`, `clippy` et les tests. `core/clippy.toml` interdit `print!`, `println!`, `eprint!`, `eprintln!` et `dbg!` : le cœur n'écrit jamais rien dans un journal. Le cœur est aussi compilé pour Android (`aarch64-linux-android`, `armv7-linux-androideabi`) avec le NDK que Flutter fige.
- **Fuzzing** : chaque parseur qui lit des octets venus de l'extérieur a une cible `cargo-fuzz` (libFuzzer) dans `core/fuzz/`. C'est un workspace à part : `libfuzzer-sys` n'entre pas dans les dépendances du cœur. Les cibles tournent en Rust stable sans sanitizer. Elles vérifient qu'aucune entrée ne fait paniquer le parseur. Elles vérifient aussi que toute entrée acceptée se réécrit à l'octet près et que les règles de `docs/PROTOCOL.md` donnent le même verdict. Une entrée prend au plus 1 s et une allocation au plus 1 Mio. Chaque PR qui touche le cœur fuzze 60 s par cible. Une campagne de 10 min par cible tourne chaque nuit et garde son corpus dans le cache d'Actions. Seules les entrées des crashs corrigés entrent dans le dépôt (`core/fuzz/regressions/`). Les tests ordinaires les rejouent à chaque PR.
- **Dépendances Rust** : `cargo-deny` (`core/deny.toml`) refuse une licence absente de sa liste, toutes compatibles avec la GPLv3. Il refuse aussi une crate qui fait du réseau (HTTP, TLS, WebSocket, QUIC, télémétrie), une faille connue de la base RustSec et toute source autre que crates.io.
- **Licences des fichiers** : `reuse lint` exige que chaque fichier déclare sa licence. Les fichiers source portent leur en-tête SPDX. `REUSE.toml` couvre ceux qui ne peuvent pas en porter : images, polices, JSON, fichiers de verrouillage et fichiers générés par Flutter ou Xcode. Les textes des licences sont dans `LICENSES/`.
- **APK release** : `scripts/check-apk-permissions.sh` lit le manifeste fusionné avec `aapt2`. Il refuse `INTERNET`, `ACCESS_FINE_LOCATION` au-delà d'Android 11 et toute permission absente de sa liste blanche. Il vérifie aussi que la sauvegarde système est coupée.
- **Site** : `scripts/check-site.py` refuse dans le site construit tout script, tout gestionnaire d'événement et toute ressource chargée depuis un autre domaine.
- **Chaîne d'approvisionnement** : chaque action est épinglée par le SHA de son commit. `zizmor` audite les workflows. Les outils téléchargés (cargo-deny, zizmor, Zola, resvg) ont une version figée et une somme de contrôle. `cargo-fuzz` se compile à version figée avec son `Cargo.lock`. `reuse` s'installe avec les hashes de toutes ses dépendances. `flutter pub get --enforce-lockfile` refuse un `pubspec.lock` qui changerait.
- **Mises à jour** : Dependabot propose chaque semaine les mises à jour des actions, des crates, des paquets Dart et de `reuse`. Une version doit avoir une semaine avant d'être proposée : une version piégée est le plus souvent retirée en quelques jours.
- Chaque job a une durée maximale. Les workflows n'ont que le droit de lire le dépôt.
