# Plan 5 : éditeur — design

> Complète la spec V1 (`docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md`, section « Éditeur »).
> Les décisions marquées **(utilisateur)** viennent de la conversation du 2026-12-13. Les autres sont des propositions
> acceptées ou des choix laissés au builder, signalés comme tels.

## Intention

L'éditeur sert surtout à **réduire un clip de 2 min au bon moment avant de le partager** **(utilisateur)** :
- couper le début et la fin, et retirer des passages ;
- baisser ou couper des voix (Discord, micro) ;
- sortir une **version verticale** pour TikTok, YouTube Shorts et Reels **(utilisateur)**.

C'est un éditeur d'un seul clip, pas un logiciel de montage. Il doit être agréable à l'usage : le réglage des voix
s'entend **en direct** **(utilisateur)**.

## Objectifs

1. Ouvrir un clip de la bibliothèque dans l'éditeur.
2. Couper le début et la fin, et retirer un ou plusieurs passages du milieu.
3. Rogner l'image (format Original).
4. Choisir le format : **Original**, **Vertical rognage** ou **Vertical fond flou** **(utilisateur : A et B)**.
5. Régler le son, piste par piste, **en direct** pendant la lecture.
6. Exporter une copie (rapide ou précise). **L'original n'est jamais modifié.**
7. **Mémoriser les réglages** de chaque clip, pour les retrouver en le rouvrant **(utilisateur)**.

## Hors périmètre

- **Pour plus tard :**
  - disposition verticale « superposée » (deux zones du clip l'une au-dessus de l'autre) **(utilisateur : C plus tard)** ;
  - cadre vertical qui suit l'action (images clés) : en V1, le cadre est **fixe** sur tout le clip ;
  - store d'addons **(utilisateur : idée gardée pour la V3)** ;
  - texte, titres, transitions, changement de vitesse, export GIF, préréglage « Discord < 10 Mo » (V2) ;
  - upload : le Plan 6 ajoutera « Partager ».
- **Jamais :** montage de plusieurs clips.

## Anti-objectifs (échec même si « ça marche »)

- **Toucher à l'original** : le réécrire, le renommer ou le perdre.
- **Gêner l'enregistrement** : un export ou un aperçu qui empêche le replay buffer de tourner ou de sauvegarder un clip.
- **Un export qui ne correspond pas à ce qu'on a vu et entendu** dans l'éditeur (coupes, cadre, volumes).
- **Une fenêtre qui charge le PC :** une fois l'éditeur fermé, rien ne doit rester en mémoire ni tourner, comme pour
  les autres fenêtres (spec : WebView2 libéré à la fermeture).

## Contraintes

- **Format des clips** (Plans 1 et 2) :
  - MP4 HEVC 8 bits, en général à la résolution native (référence : 3440×1440, 21:9), 60 fps ;
  - une image clé par seconde ;
  - le moov est en fin de fichier (pas de faststart).
- **Pistes audio** (profil par défaut `tracks = ["mix", "game", "voice", "mic", "gvm"]`, AAC 48 kHz) :
  - **Mix** : tout ce qu'on entend sur le PC (sauf l'app) plus le micro ;
  - **Jeu**, **Voix** (Discord) et **Micro** ;
  - **Jeu + Voix + Micro** (gvm) : ces trois pistes déjà additionnées.

  Selon le profil et la situation, chaque piste peut manquer : pas de Discord, pas de jeu sur le bureau, micro
  désactivé. **Il n'y a pas de piste « autres sons du PC » séparée.** Windows ne permet pas de capturer « tout sauf le
  jeu et Discord », et soustraire des pistes du Mix ne donne pas un résultat propre.
- **FFmpeg** : le build réduit du projet (`scripts/ffmpeg/`). Il contient déjà :
  - le décodage H.264, HEVC et AV1, avec d3d11va ;
  - les encodeurs AMF et AAC ;
  - le mux MP4 ;
  - les filtres `scale`, `crop`, `trim`, `atrim`, `setpts`, `asetpts`, `volume`, `amix`, `aresample`, `concat`.

  Le fond flouté demande d'ajouter à la recette au moins `split`, `gblur` (ou `boxblur`) et `overlay`. Tout
  autre composant manquant s'ajoute de la même façon : recette, nouveau SHA-256 épinglé, tests.
- **Application** (Plan 4) : app Tauri 2 + Svelte 5, thème Windows 11 (clair et sombre suivant Windows), fenêtres
  détruites à la fermeture, fabrique de fenêtres de la T8, index SQLite de la bibliothèque.

## Approches envisagées pour le lecteur

Le point dur : lire des clips HEVC à plusieurs pistes et faire entendre en direct le volume de chaque piste. Le
lecteur vidéo intégré à la fenêtre (WebView2) ne lit le HEVC que si Windows sait le décoder, et ne fait entendre
qu'une seule piste audio.

| Approche | Pour | Contre |
|---|---|---|
| **1. La fenêtre lit, l'app prépare les fichiers** (choisie) | Lecture fluide par le décodeur matériel du navigateur ; volume par piste en direct très simple (un lecteur audio par piste) ; développement raisonnable | Pistes à garder synchronisées ; sur un PC qui ne lit pas le HEVC, une copie d'aperçu H.264 à fabriquer une fois (quelques secondes) |
| 2. L'app décode et envoie les images à la fenêtre | Contrôle total, tout format, même calcul qu'à l'export | Envoyer 30 à 60 images/s à la fenêtre coûte cher (aperçu réduit) ; un lecteur complet à écrire |
| 3. Surface vidéo native sous l'interface web | Meilleure qualité et performance | Superposition native et web fragile (le cadre vertical et les menus doivent passer au-dessus) ; risqué pour un gain faible |

**Choix de l'utilisateur : 1**, pour le son en direct avec une lecture légère et le moins de code.

## Ce qui est décidé

### Ouvrir l'éditeur

- On l'ouvre par une action **« Éditer »** de la bibliothèque : menu de la carte, barre d'outils de la sélection et
  entrée « Éditeur » de la navigation. Le double-clic continue d'ouvrir le lecteur de Windows. *(proposition
  acceptée)*
- L'éditeur a **sa propre fenêtre**, créée par la fabrique de fenêtres et détruite à la fermeture. *(proposition
  acceptée)*
- Il n'y a qu'une fenêtre d'éditeur à la fois : « Éditer » sur un autre clip la réutilise. Rien n'est perdu, puisque
  les réglages sont mémorisés au fil de l'eau. *(choix du builder possible ; proposition)*
- Seuls les **clips** s'éditent. « Éditer » n'apparaît pas pour un screenshot.

### L'écran (disposition B, **utilisateur**)

Maquette : `docs/design/2026-12-plan-5-maquette-editeur.html`, option B (l'option A, écartée, y reste pour mémoire). L'icône 🔊 du croquis ci-dessous est une icône de haut-parleur, pas un emoji.

```
┌ Éditeur — <nom du clip> ───────────────────────────────────────────────────┐
│ FORMAT [Original | Vertical · rognage | Vertical · fond flou]  [Rogner…]    │
│                                          [Annuler] [Fermer] [Exporter…]    │
│ ┌────────────────────────── aperçu ──────────────────────────┐             │
│ │            (cadre vertical 9:16 déplaçable)                 │             │
│ └─────────────────────────────────────────────────────────────┘             │
│ ▶ 0:31.4 / 1:31.0 (après coupes)        [Couper ici] [Début ici] [Fin ici] │
│            ┌ règle 0:00 … 2:00 ─────────────────────────────────┐           │
│            │ ⟦ frise d'images   ▨▨ passage retiré ▨▨   │ ⟧      │           │
│ SON  ( Son d'origine | Pistes séparées )                         │           │
│ Jeu    [🔊] ──●── 100 %  │ forme d'onde alignée sur la frise      │           │
│ Voix   [🔊] ──●──  55 %  │ …                                      │           │
│ Micro  [🔇] ●────  coupé │ …                                      │           │
└─────────────────────────────────────────────────────────────────────────────┘
```

- **Frise** : poignées de début et de fin ; « Couper ici » découpe à la tête de lecture, et un passage peut être
  retiré (hachuré) puis rétabli. La durée affichée est celle **après coupes**, et la lecture saute les passages
  retirés.
- **Une ligne par piste** : nom, bouton muet, volume de 0 à 200 % (*le maximum est une proposition*), et forme d'onde
  alignée sur la frise. On voit ainsi où quelqu'un parle avant de baisser sa piste.
- **Annuler et Rétablir** pendant la session (Ctrl+Z / Ctrl+Y).
- **Raccourcis** : espace pour lire ou mettre en pause, I et O pour le début et la fin, S pour « Couper ici ». *(proposition ; le
  builder peut compléter)*
- Thème, composants et ton identiques au reste de l'app (Plan 4).

### Format et image

- **Original** : l'image est gardée telle quelle, ou rognée avec « Rogner… » (cadre sur l'aperçu, proportions libres,
  16:9, 4:3 ou 1:1). Le résultat garde la résolution du cadre, ramenée à des dimensions paires.
- **Vertical · rognage** : un cadre 9:16 sur toute la hauteur de l'image, qu'on déplace horizontalement. Il est
  **fixe** sur toute la durée. Sortie en 1080×1920.
- **Vertical · fond flou** : l'image entière, à la largeur, centrée verticalement, sur un fond fait de la même image
  agrandie pour remplir le 9:16 et floutée. Sortie en 1080×1920. La force du flou est fixe (choisie par le builder).
- L'aperçu montre le résultat :
  - **Vertical rognage** : la partie hors cadre est assombrie.
  - **Vertical fond flou** : la composition est simulée dans la fenêtre (image floutée en CSS derrière), sans
    réencodage.

### Son

- **Deux modes** au-dessus des pistes **(utilisateur)** :
  - **Son d'origine** (par défaut) : le Mix tel quel, avec un seul volume et un bouton muet. Il garde tout ce que
    l'utilisateur entendait (musique, notifications…).
  - **Pistes séparées** : une ligne pour chaque piste Jeu, Voix et Micro **présente** dans le clip. Le son exporté est
    leur somme, volumes appliqués : **les autres sons du PC n'y sont pas.** Toucher le volume ou le muet d'une piste
    passe automatiquement dans ce mode, avec une note courte qui le dit.
- La piste Jeu + Voix + Micro n'est pas proposée à l'édition : le mode Pistes séparées la remplace.
- **Cas particuliers :**
  - Un clip sans aucune piste Jeu, Voix ni Micro n'offre que Son d'origine.
  - Un clip sans Mix mais avec des pistes séparées s'ouvre directement en Pistes séparées.
  - Un clip sans audio n'affiche pas de section Son.
- Tout réglage s'entend **en direct** pendant la lecture **(utilisateur)**.

### Lecteur (approche 1)

- **À l'ouverture**, l'app extrait **sans réencoder** la vidéo et chaque piste audio utile dans des fichiers
  temporaires lisibles par la fenêtre (MP4 vidéo seule, et un M4A par piste).
- **Vidéo** : lue par l'élément vidéo de la fenêtre si celle-ci sait lire le HEVC. Sinon, l'app fabrique **une
  fois** une copie d'aperçu H.264 avec AMF, à une résolution réduite (*proposition : 1280 px de large*). Une
  progression s'affiche pendant ce temps.
- **Son** : un lecteur par piste (Web Audio, un gain par piste), calé sur l'horloge de la vidéo. Écart visé :
  **≤ 40 ms** entre l'image et le son, recalé après chaque saut, pause ou reprise.
- **Fichiers servis** à la fenêtre par un protocole de l'app qui accepte les requêtes partielles (*Range*), pour
  pouvoir se déplacer dans la vidéo. Seuls les fichiers de l'éditeur sont accessibles par ce protocole.
- **Frise d'images et formes d'onde** : calculées par l'app avec FFmpeg, en tâche de fond, au rythme lent des
  miniatures.
- **Fichiers temporaires** : dans `%LOCALAPPDATA%\Raidtech Clipper\editor\`, supprimés à la fermeture de l'éditeur
  et nettoyés au démarrage de l'app s'il en reste.

### Export

- « Exporter… » ouvre un petit panneau : format (repris de la barre), qualité, nom du fichier, puis « Exporter une
  copie ». **La qualité n'est que le choix Rapide / Précis.** Il n'y a pas de niveau de débit à régler ; les débits
  sont fixés par format. *(choix de l'assistant)*
- **Coupes en mode rapide** *(choix de l'assistant)* : on n'enlève jamais ce que l'utilisateur voulait garder.
  - Le début recule à l'image clé précédente.
  - Pour les passages retirés, l'export garde jusqu'à l'image clé qui suit leur début, et ne reprend qu'à l'image clé
    qui précède leur fin. Le passage retiré rétrécit donc d'un côté comme de l'autre.
  - La fin est gardée telle quelle, puisqu'on peut s'arrêter sur n'importe quelle image.
  - Quand Rapide est choisi, la frise montre les coupes ajustées, et le panneau indique l'écart (par exemple
    « +0,4 s au début »). Ce qu'on voit reste donc ce qui sera exporté.
  - Rapide est proposé par défaut quand il n'y a pas de rognage.
- **Original** :
  - garde **toutes les pistes utiles** : en tête un Mix (d'origine, ou recalculé en Pistes séparées), puis Jeu, Voix
    et Micro avec leurs volumes appliqués. La copie reste éditable ;
  - **rapide** quand il n'y a que des coupes et des réglages de son. L'image est copiée sans réencodage, les coupes
    tombent sur les images clés (à la seconde près) et le son est réencodé en AAC si besoin ;
  - **précis** quand il y a un rognage, ou si on le choisit : l'image est réencodée par AMF, avec des coupes à
    l'image près, dans le même codec que l'original (*proposition*).
- **Vertical** (les deux) : toujours précis, **H.264** 1080×1920, avec **une seule piste**, le mix, en AAC. MP4
  faststart, parce que la copie est faite pour être envoyée.
- **Débit de l'export précis** : proche de celui de l'original pour Original ; adapté au 1080×1920 pour Vertical
  (*valeurs laissées au builder*).
- **Fichier produit** :
  - placé dans le **même dossier de jeu** que l'original ;
  - nommé `<nom de l'original> (édité).mp4` ou `<nom de l'original> (vertical).mp4`, avec ` (2)`, ` (3)`… si le nom
    est pris ;
  - écrit via un `.part` puis renommé, comme les clips ;
  - indexé aussitôt dans la bibliothèque, qui doit le classer au même jeu et à la date de l'original.

  Aujourd'hui, la bibliothèque ne lit la date que dans un nom qui finit par `AAAA-MM-JJ HH-MM-SS`, éventuellement
  suivi de ` (n)` (`taken_at_from_name`, `strip_number`, `is_own_part` dans `clipper-library/src/scan.rs`).
  **On lui apprend les suffixes ` (édité)` et ` (vertical)`**, chacun éventuellement suivi de ` (n)`, pour la date
  comme pour la reconnaissance des `.part`. *(choix de l'assistant)* Si l'original a été renommé et ne porte plus
  de date, la copie prend comme aujourd'hui la date de création de son fichier.
- **Pendant l'export** : une progression s'affiche. Fermer l'éditeur ne l'arrête pas ; un toast annonce la fin ou
  l'échec, avec « Afficher dans la bibliothèque ». On peut annuler l'export, et un export annulé ou raté ne laisse
  aucun fichier.
- **Ne jamais gêner l'enregistrement** :
  - l'export tourne en priorité basse ;
  - il ne doit ni empêcher le replay buffer de tourner, ni l'empêcher de sauvegarder. Le replay buffer utilise aussi
    AMF, et il tourne en continu tant qu'un jeu est détecté. *(choix de l'assistant)* :
    - **Première tâche du plan** : un essai qui lance un export AMF pendant que le buffer encode, sur la carte de
      référence (RX 7900 XT), et qui vérifie que les deux avancent et qu'un clip sauvé pendant l'export est complet.
    - Si deux sessions ne cohabitent pas, l'export précis attend que le buffer soit arrêté. L'éditeur affiche alors
      « Export en attente : le replay buffer tourne », avec un bouton pour mettre le buffer en pause. L'export rapide
      n'encode pas d'image et n'est pas concerné. Pas d'encodage logiciel : x264 est sous GPL et n'est pas dans le
      build.

### Préréglages d'export *(proposition de l'assistant, en remplacement du store d'addons ; à faire en dernier, et retirable si le plan grossit trop)*

- Les trois formats (Original, Vertical rognage, Vertical fond flou) sont décrits comme des **préréglages** : petits
  fichiers TOML (nom, format, résolution, codec, débit, pistes). Ceux de l'app sont intégrés.
- L'utilisateur peut en **ajouter** en déposant un fichier dans `%APPDATA%\Raidtech Clipper\presets\`, ou par
  « Importer un préréglage ». Il peut ainsi en partager sans qu'aucun code étranger ne tourne.

### Mémoire des réglages **(utilisateur)**

- Les réglages d'un clip sont **enregistrés au fil de l'eau** dans l'index de la bibliothèque, liés à l'élément de
  l'original : coupes, passages retirés, format, cadre, mode son, volumes et dernier choix d'export. Le renommage du
  clip ne les perd pas.
- Rouvrir l'original dans l'éditeur les restaure. Un bouton « Tout réinitialiser » revient au clip brut.
- Si le fichier original change (taille ou date), les réglages restent, mais les coupes au-delà de la nouvelle durée
  sont ramenées dans le clip, avec un avertissement.
- Supprimer l'original (corbeille) supprime ses réglages.

## Laissé au builder

- Découpage en tâches et organisation du code (crate `clipper-edit` prévue par la spec, ou module de
  `clipper-library`).
- Méthode de détection du HEVC dans WebView2 (`canPlayType`, MediaCapabilities, essai de décodage) et paramètres de
  la copie d'aperçu.
- Algorithme de synchronisation des pistes audio avec la vidéo, dans la limite de 40 ms.
- Filtres FFmpeg exacts de l'export, débits, force du flou, et chemin de décodage pour l'export précis (d3d11va ou
  logiciel).
- Format de stockage des réglages et migration du schéma SQLite.
- Raccourcis clavier en plus de ceux proposés, accessibilité (tout doit rester utilisable au clavier, comme la
  bibliothèque).

## Vérification attendue

- **Tests unitaires** : modèle d'édition (coupes, passages, durée après coupes, cadre, volumes), calcul des filtres
  d'export, nommage des copies, mémoire des réglages.
- **Tests d'intégration** (GPU, ignorés par défaut) : export rapide et précis d'un vrai clip HEVC multipiste, puis
  `ffprobe` sur la copie, qui doit avoir :
  - la bonne durée ;
  - les bonnes pistes ;
  - la bonne résolution (1080×1920 en vertical) ;
  - un son conforme, une piste muette restant silencieuse ;
  - un original intact, vérifié par empreinte.
- **Export pendant l'enregistrement** : un clip sauvé pendant un export est complet.
- **Fiche d'essais pour l'utilisateur** :
  - lecture fluide d'un clip 3440×1440 à 60 fps ;
  - son en direct sans décalage perceptible ;
  - copie verticale lue sur un téléphone et acceptée par une plateforme ;
  - mémoire des réglages après fermeture et réouverture.
