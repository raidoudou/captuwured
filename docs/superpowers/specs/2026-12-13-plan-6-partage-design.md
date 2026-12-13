# Plan 6 : partage — design

> Ce document complète la spec V1 (`docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md`, section
> « Upload (Fireshare) ») et la remplace là où elles divergent.
>
> - **(utilisateur)** : décision prise dans la conversation du 2026-12-13.
> - **(proposition)** : choix de l'assistant, accepté ou laissé au builder ; chacun est signalé comme tel.

## Intention

Partager un clip ou une capture d'écran **en un geste**, avec des amis qui regardent le lien sur Discord **sans compte**
**(utilisateur)**. Le logiciel est open source et doit aussi servir à d'autres joueurs **(utilisateur)**. Le partage ne
dépend donc pas que de Fireshare : il y a trois façons de partager.

1. **Fireshare** : envoi sur le serveur de l'utilisateur. Le lien est copié dans le presse-papier.
2. **Copier pour Discord** : une copie encodée pour tenir sous la limite de taille de Discord, mise dans le
   presse-papier comme fichier. L'utilisateur la colle (Ctrl+V) dans n'importe quelle conversation **(utilisateur)**.
3. **Uploader personnalisé** au format ShareX (`.sxcu`). Un modèle catbox.moe est fourni, pour partager sans compte ni
   serveur. Le format ouvre aussi la porte aux hébergeurs auto-hébergés (Zipline, XBackBone…).

## Objectifs

1. Partager vers la destination par défaut d'un geste, ou vers une autre via « Partager vers… ».
2. **Fireshare** :
   - envoi par jeton ;
   - lien retrouvé puis copié dans le presse-papier, avec une notification ;
   - choix **publique / privée** **(utilisateur)**.
3. **Copier pour Discord** : la copie tient sous la limite et part dans le presse-papier comme fichier.
4. **Uploader `.sxcu`** : import d'un fichier ShareX, envoi, lien copié.
5. **Envoi automatique** après un clip, réglé par profil de jeu.
6. **Moment de l'envoi** pendant le jeu, au choix par profil **(utilisateur : les trois options)** :
   - tout de suite avec un débit limité (défaut) ;
   - après la partie ;
   - tout de suite sans limite.
7. **File d'attente persistée** : un envoi coupé (réseau, redémarrage) reprend tout seul.
8. **Pistes envoyées** : le mix complet par défaut. Option par profil « retirer voix/micro » (spec V1).
9. Le lien et l'état « Partagé » sont enregistrés dans la bibliothèque.
10. Les captures d'écran se partagent aussi vers les trois destinations.

## Hors périmètre

- **Pour plus tard :**
  - webhook Discord (poster automatiquement dans un salon) **(utilisateur : retiré du Plan 6)** ;
  - magasin d'extensions, où le webhook pourrait devenir une extension **(utilisateur : à rediscuter après la V1)** ;
  - YouTube (connexion Google, quotas, validation de l'app par Google), S3 ;
  - double authentification Fireshare pour la mise en publique (voir plus bas) ;
  - proposition au projet Fireshare d'un champ « publique/privée » dans l'envoi par jeton, qui rendrait le mot de passe
    inutile ;
  - partage d'un montage de plusieurs clips.
- **Jamais :** hébergement fourni par le projet, compte Raidtech, télémétrie.

## Anti-objectifs (échec même si « ça marche »)

- **Gêner le jeu** :
  - un envoi qui fait monter le ping pendant une partie en ligne alors que l'utilisateur a choisi le débit limité ou
    « après la partie » ;
  - un encodage qui fait perdre des images au replay buffer.
- **Fuite de secret** : le jeton, le mot de passe ou un en-tête d'authentification `.sxcu` écrit en clair dans un fichier,
  un journal ou une URL.
- **Envoyer ce que l'utilisateur ne voulait pas envoyer** : sa voix ou son micro quand « retirer voix/micro » est actif ;
  un fichier vers une autre destination que celle choisie.
- **Toucher à l'original** : le partage ne le modifie, ne le renomme et ne le déplace jamais.
- **Un lien copié qui ne marche pas** : copier un lien avant que le serveur ne l'ait réellement.
- **Perdre un envoi en silence** : tout échec définitif se voit dans une notification et dans la bibliothèque.

## Contraintes

- **Clips** (Plans 1 et 2) :
  - MP4 HEVC 8 bits, en général à la résolution native (référence 3440×1440), 60 fps ;
  - moov en fin de fichier ;
  - pistes possibles `mix`, `game`, `voice`, `mic`, `gvm` ; chacune peut manquer.
- **Captures** : PNG.
- **Export** (Plan 5, crate `clipper-edit`) : export précis AMF en priorité basse, sortie H.264, `Writer` faststart qui
  n'écrase jamais, nom libre réservé. **Un seul export à la fois** (`ExportJobs` de l'app). Les sessions AMF de l'export et
  du replay coexistent (`AMF_SHARED = true`, 0 image perdue mesurée).
- **Bibliothèque** (Plan 4) : index SQLite `%APPDATA%\Raidtech Clipper\library.db`, schéma v2. Colonnes `upload_status` et
  `share_url` déjà là et toujours vides ; la carte affiche « Partagé » quand `upload_status == "done"`.
- **Profils** (Plan 3) : la clé `upload_auto` est déjà lue et ignorée. Tout nouveau réglage suit le même modèle :
  défaut → profil par défaut → profil du jeu.
- **Application** (Plan 4) : Tauri 2 + Svelte 5, notifications Windows, fenêtres détruites à la fermeture.
- **Fireshare** (vérifié le 2026-12-13 sur `fireshare-app/fireshare`, branche main, release v1.10.0 ; le dépôt
  `ShaneIsrael/fireshare` redirige vers celui-ci) :
  - Envoi :
    - `POST /api/upload/token`, multipart, champ `file`, plus `title`, `game` (nom, insensible à la casse ; un nom inconnu
      donne 400), `lastModified` (ms) ;
    - en-tête `Authorization: Bearer <jeton>` ;
    - réponse 201 `{"status":"accepted",…}` : le fichier est sur le disque et l'analyse en arrière-plan est lancée ;
    - 409 : doublon, le corps n'a pas l'URL pour une vidéo privée.
  - Envoi par morceaux : `POST /api/upload/token/chunked`, champs `blob`, `chunkPart` (à partir de 1), `totalChunks`
    (≤ 20 000), `checkSum`, `fileName`, `fileSize`. Les morceaux intermédiaires renvoient 202 `{"received","total"}`,
    le dernier renvoie 201 ou 409. Les morceaux reçus sont gardés un jour.
  - Autres appels :
    - `GET /api/upload/token` valide le jeton (`username`, `images_enabled`…) ;
    - `GET /api/upload/token/exists?video_id=<hex>` (ou `image_id`) renvoie `{"exists":true,"url":"/w/<id>"}` une fois
      la vidéo analysée ;
    - erreurs : 401 jeton invalide, 429 trop d'essais (`Retry-After`), 503 image envoyée alors que le serveur n'a pas de
      dossier d'images.
  - Identifiant : `xxh3_128` des 16 premiers Mo du fichier, en hexadécimal (32 caractères). Mo ou Mio : à vérifier dans
    `util.py`.
  - Visibilité :
    - toute nouvelle vidéo est **privée** ;
    - « privée » la cache seulement des listes : `/w/<id>` et le flux restent lisibles **sans compte** par qui a le lien
      (le flux ne vérifie que le mot de passe propre à une vidéo) ;
    - le jeton ne peut pas changer la visibilité. Seul `PUT /api/video/details/<id>`, corps JSON `{"private": false}`, le
      fait, avec la session d'un compte ouvert par `POST /api/login` `{"username","password"}` (cookie de session). Un
      compte à double authentification répond `{"mfa_required": true}`.
- **ShareX** : format documenté sur https://getsharex.com/docs/custom-uploader. catbox.moe publie ses propres `.sxcu`.
  L'envoi anonyme se fait sur `https://catbox.moe/user/api.php`, champs `reqtype=fileupload` et `fileToUpload`.
- **Discord** : la limite d'un fichier joint dépend du compte (Nitro) et du serveur (boost). La documentation actuelle
  indique 20 Mio par défaut, mais Discord l'a changée plusieurs fois : la vérifier au moment de construire.

## Approches envisagées

| Approche | Pour | Contre |
|---|---|---|
| **1. Dans le processus de l'app** (choisie) | Réutilise l'export précis du Plan 5, sa file à un export et sa priorité basse. File d'attente dans la base de la bibliothèque, à côté des liens. Envois réseau sur un fil à part, avec un plafond de débit. Client HTTP bloquant léger, chiffrement intégré. | Un plantage du réseau doit être bien isolé (un fil, `catch_unwind`, comme les exports) |
| 2. Processus d'envoi séparé | Isolation totale | Complexité (communication, cycle de vie) sans gain réel |
| 3. File d'attente en fichiers JSON, client HTTP asynchrone | — | La base fait déjà la persistance. Un moteur asynchrone complet alourdit l'app pour des envois qui passent un par un |

**Choix : 1**, proposé par l'assistant et accepté par l'utilisateur (« Oui, écris-la »).
- **Nouvelle crate `clipper-upload`** (prévue par la spec V1) : le trait `UploadProvider` et les destinations Fireshare et
  `.sxcu`. Elle reste indépendante de Tauri et testable seule.
- **Copie de partage et copie Discord** : des exports `clipper-edit` avec leurs propres réglages.
- **L'app** orchestre la file, les secrets, le presse-papier et les notifications.

## Ce qui est décidé

### Destinations et geste

- **Trois destinations** **(utilisateur)** : Fireshare, Copier pour Discord, uploaders `.sxcu` (plusieurs possibles, avec
  catbox.moe fourni d'office).
- **Destination par défaut** **(proposition acceptée)** :
  - une destination globale, que chaque profil de jeu peut remplacer ;
  - « Partager » (geste rapide) l'utilise ;
  - « Partager vers… » propose toutes les destinations configurées.
  - Copier pour Discord peut être la destination par défaut d'un profil, jamais d'office.
- **Bibliothèque**, menu contextuel :

  ```
  Partager                     (destination par défaut)
  Partager vers…  ▸ Fireshare
                    Copier pour Discord
                    catbox.moe
  Copier le lien               (si déjà partagé)
  ```

  Un raccourci clavier « Partager » s'ajoute, comme E pour Éditer ; la touche est au choix du builder.
- **Éditeur** : une fois un export fini, le bandeau d'état propose « Partager » sur la copie exportée. On partage alors
  l'export tel quel, sans nouvelle copie quand il est déjà en H.264 avec une seule piste et pas trop lourd pour la
  destination **(proposition)**.
- **Une destination non configurée** n'apparaît pas dans « Partager vers… », sauf Copier pour Discord et catbox.moe, qui
  marchent sans réglage. Si la destination par défaut n'est pas configurée, « Partager » ouvre les réglages de partage.

### Fireshare **(utilisateur : approche A, connexion du compte)**

- **Réglages :**
  - adresse du serveur, jeton d'envoi, identifiant et mot de passe du compte ;
  - un bouton « Tester » vérifie le jeton (`GET /api/upload/token`) puis la connexion du compte ;
  - une adresse en `http://` est acceptée, avec un avertissement : le jeton et le mot de passe passent alors en clair sur
    le réseau.
- **Visibilité** :
  - réglage « publique / privée », par défaut **privée**, remplaçable par profil et au moment de partager ;
  - en publique, après l'envoi et une fois le lien obtenu, l'app ouvre une session avec le compte et envoie
    `PUT /api/video/details/<id>` `{"private": false}`.
- **Double authentification** : la mise en publique n'est pas disponible. Le choix « publique » est grisé avec
  l'explication, ou si le compte change, la vidéo reste privée et la notification le dit. **Le lien marche quand même.**
- **Titre et jeu** : le nom du fichier du clip et le nom du jeu. Si Fireshare ne connaît pas le jeu (400), l'app renvoie
  sans le champ `game` plutôt que d'échouer **(proposition)**.
- **Lien** :
  - l'app calcule l'identifiant de la copie envoyée ;
  - elle interroge `exists` avec un délai croissant jusqu'à obtenir l'`url` (plafond par exemple 10 min, au choix du
    builder) ;
  - le lien complet est l'adresse du serveur suivie de `/w/<id>` ;
  - le lien n'est copié **qu'une fois `exists` positif** ;
  - un 409 est traité comme un succès, en retrouvant le lien de la même façon.
- **Gros fichiers** : envoi par morceaux au-delà d'un seuil, qui permet aussi la reprise. Le seuil et la taille des
  morceaux sont au choix du builder.
- **Captures** : envoyées en PNG. Un 503 (pas de dossier d'images sur le serveur) donne un message clair : « Votre
  Fireshare n'accepte pas les images ». Le lien suit le même chemin avec `image_id` et `/i/<id>`.
- **Version trop ancienne** (routes absentes, 404) : message « Mettez Fireshare à jour » (spec V1).

### Copier pour Discord **(utilisateur)**

- **Geste :**
  - « Copier pour Discord » encode une copie qui tient sous la limite, en quelques secondes ;
  - le fichier est mis dans le presse-papier comme fichier (format Windows de liste de fichiers, celui de l'Explorateur) ;
  - notification : « Prêt — collez-le dans Discord (Ctrl+V) ».
- **Limite** :
  - réglage global, par défaut la limite gratuite de Discord vérifiée au moment de construire ;
  - les choix proposés suivent les paliers Nitro et boost ;
  - l'encodage vise la limite avec une marge (proposition : 5 %).
- **Son** : même règle que la copie de partage, « retirer voix/micro » compris (voir plus bas).
- **Qualité** : le débit vidéo vient de la taille visée, de la durée et d'un débit audio fixe. La résolution baisse par
  paliers quand le débit baisse.

  | Durée (limite de 20 Mio) | Copie |
  |---|---|
  | jusqu'à ~1 min | 1080p, bonne qualité |
  | 1 à 2 min | 720p, qualité correcte |
  | au-delà | refusée : « Trop long pour Discord, coupez-le dans l'éditeur ou partagez vers Fireshare » |

  Les seuils sont calculés à partir des débits, pas codés en secondes : ils suivent la limite choisie. Le débit plancher
  de chaque palier est au choix du builder. Le format d'image d'origine (21:9) est conservé.
- **Fichier** :
  - la copie reste à côté de l'original sous le nom « `<nom> (Discord).mp4` », avec la même règle de nom libre que les
    copies « (édité) » ;
  - la bibliothèque la reconnaît comme une copie (suffixe ajouté à ceux du Plan 5) ;
  - si une copie Discord à jour existe déjà, elle est réutilisée au lieu d'être réencodée.
- **Captures** : l'image est copiée dans le presse-papier, avec le code de copie des captures du Plan 3. Pas de
  réencodage, sauf si le PNG dépasse la limite ; il est alors converti en JPEG.
- **Rien n'est envoyé sur le réseau.** La destination n'a ni file d'attente ni débit limité. Elle passe seulement par la
  file des exports pour l'encodage.

### Uploader personnalisé `.sxcu` **(proposition acceptée)**

- **Import** :
  - depuis les réglages ;
  - l'app montre le nom du service, l'adresse et les champs qui seront envoyés, puis demande confirmation ;
  - plusieurs uploaders possibles, chacun avec un nom.
- **Sous-ensemble géré** :
  - `RequestMethod` POST ou PUT ;
  - `Body` `MultipartFormData` ou `Binary` ;
  - `FileFormName`, `Arguments`, `Headers` ;
  - `URL` lu dans la réponse : texte brut, chemin JSON, avec les syntaxes `{json:…}` et `$json:…$` ;
  - `ErrorMessage`.
  Tout le reste (regex, XML, OAuth, autres corps…) est **refusé à l'import**, avec la raison. Le détail exact est au choix
  du builder.
- **Secrets** : les valeurs des `Headers` (et des `Arguments` qui ressemblent à une clé) sont rangées dans le
  Gestionnaire d'identification Windows. Le fichier gardé dans les réglages n'en contient pas.
- **catbox.moe** est fourni d'office, envoi anonyme. Avant le premier envoi, l'app prévient une fois que le fichier
  devient public chez un hébergeur tiers.
- **Taille** : un fichier plus gros que la limite connue du service est refusé avant l'envoi. La limite est connue pour
  catbox (à vérifier) ou reçue en erreur HTTP 413.

### Copie de partage (Fireshare et `.sxcu`)

- **Contenu** : H.264 (AMF), une seule piste audio AAC, muxée en **faststart**. L'original HEVC reste intact (spec V1).
- **Qualité** **(proposition)** : hauteur au plus 1080 en gardant le format d'image (3440×1440 → 2580×1080), fps
  d'origine plafonné à 60, débit selon la résolution, environ 12 Mbit/s en 1080p. Le chiffre final est au choix du
  builder.
- **Son** (règle commune à la copie de partage et à la copie Discord) :
  - par défaut, la piste **Mix**. Si le clip n'a pas de Mix, la piste **Jeu + Voix + Micro** (même contenu, comme le
    Plan 5, R4). Sans aucune des deux, la piste Jeu, sinon une copie sans son **(proposition)** ;
  - avec « retirer voix/micro » (profil), la piste **Jeu** seule. Il n'existe pas de piste « tout sauf voix et micro », et
    on ne peut pas soustraire proprement des pistes du Mix (Plan 5) ;
  - **sans piste Jeu, le partage est refusé** avec un message, plutôt que d'envoyer la voix de l'utilisateur
    **(proposition, priorité à la vie privée)**. L'utilisateur peut alors passer par l'éditeur ;
  - le réglage utilisé est celui du profil du jeu du clip, au moment de la demande ;
  - **un export de l'éditeur** partagé depuis l'éditeur part tel que l'utilisateur l'a réglé et entendu, sans appliquer
    « retirer voix/micro ». L'éditeur est justement le moyen de choisir ses pistes à la main **(proposition)**.
- **Emplacement** : dans le cache de l'app (`%LOCALAPPDATA%\Raidtech Clipper\`). Elle est gardée tant que l'envoi n'est
  pas fini, pour la reprise, puis supprimée.
- **Partage d'une capture** : le PNG d'origine est envoyé tel quel.

### File d'attente et moment de l'envoi

- **Persistance** : une nouvelle table de la base de la bibliothèque (schéma v3), avec migration comme en v2.
  - Une ligne par partage : média, destination, réglages figés au moment de la demande, étape, progression, erreur,
    nombre d'essais, lien, dates.
  - **Étapes** : en attente → copie → envoi → lien → (mise en publique) → fait / échoué / annulé.
  - **Plusieurs partages d'un même média** sont permis, un par destination. `media.upload_status` et `media.share_url`
    résument le dernier partage réussi qui donne un lien, pour la carte et « Copier le lien ».
- **Un seul partage réussi par média et par destination** **(proposition)** :
  - redemander un partage déjà fait recopie le lien existant (ou, pour Discord, remet la copie existante dans le
    presse-papier) sans rien renvoyer : une nouvelle copie n'aurait pas le même identifiant Fireshare et créerait un
    doublon sur le serveur ;
  - un partage en échec ou annulé peut être relancé ;
  - « Partager vers… » marque les destinations déjà faites.
- **Ordre des travaux** :
  - les copies passent dans la **même file que les exports de l'éditeur**, une à la fois, en priorité basse ;
  - `ExportJobs` (Plan 5), qui refuse aujourd'hui un second export (« Un export est déjà en cours »), devient une vraie
    file. **Un export demandé dans l'éditeur passe devant les copies de partage en attente**, sans jamais interrompre
    celle en cours ; une copie demandée à la main passe devant celles de l'envoi automatique **(proposition)** ;
  - les envois réseau passent un par un sur leur propre fil ;
  - pendant qu'un envoi part, la copie suivante peut s'encoder.
- **Reprises** :
  - les erreurs passagères (réseau, 5xx, 429 avec `Retry-After`) sont réessayées avec un délai croissant ;
  - les erreurs définitives (401, 400, fichier refusé, original disparu) passent en échec avec un message clair ;
  - au démarrage, les partages non finis reprennent : à l'étape copie, la copie est refaite ; à l'étape envoi, l'envoi
    par morceaux repart du dernier morceau reçu, sinon depuis le début.
- **Annuler et réessayer** : depuis la bibliothèque.
- **Moment de l'envoi** **(utilisateur)**, réglage de profil, appliqué **pendant qu'un jeu est détecté** :
  - `limite` (défaut) : l'envoi part tout de suite, débit plafonné. Le plafond est un réglage global, par exemple
    5 Mo/s **(proposition)** ;
  - `apres_partie` : la copie se fait tout de suite, l'envoi attend que le jeu soit fermé (détection du Plan 3) ;
  - `immediat` : plein débit.

  Hors jeu, et pour tout partage lancé à la main depuis la bibliothèque ou l'éditeur, l'envoi part à plein débit. Si un jeu
  démarre pendant un envoi, la règle du nouveau profil s'applique au prochain morceau ou à la prochaine seconde.
- **Envoi automatique** :
  - `upload_auto = true` sur un profil : chaque clip sauvegardé crée un partage vers la destination de ce profil ;
  - les captures d'écran ont leur propre option, réglable par profil et **désactivée par défaut** **(utilisateur)**.
    Activée, chaque capture prise en jeu part vers la destination du profil, avec les mêmes règles de moment d'envoi.
    Avec Copier pour Discord, c'est l'image qui est mise dans le presse-papier. Si le Fireshare n'accepte pas les images
    (503), une seule notification le dit, et les captures suivantes ne sont plus envoyées automatiquement jusqu'au
    prochain test réussi dans les réglages **(proposition)** ;
  - toutes les destinations sont permises **(proposition)** :
    - avec Copier pour Discord, chaque clip donne une copie Discord mise dans le presse-papier ;
    - pour catbox.moe ou un autre `.sxcu`, l'avertissement « le fichier devient public » doit avoir été accepté dans
      les réglages au moment de choisir cette destination pour l'envoi automatique. Il ne s'affiche jamais en jeu.

### Résultat

- **Succès :**
  - le lien est copié dans le presse-papier, avec une notification « Lien copié » qui permet de l'ouvrir ;
  - le lien est enregistré, et la carte de la bibliothèque affiche « Partagé » ;
  - « Copier le lien » le recopie plus tard.
- **Envoi automatique en jeu** : le presse-papier est remplacé quand même, puisque c'est la promesse de la spec V1 (« lien
  dans le presse-papier sans autre action que la touche »). La notification reste discrète.
- **Échec** : une notification qui dit quoi et pourquoi, en français ; la carte indique l'échec, avec « Réessayer ».
- **Suivi** : un petit panneau « Partages » dans la bibliothèque liste les partages en cours et récents (progression,
  annuler, réessayer). Sa forme est à valider sur maquette avec l'utilisateur en début de plan, comme aux Plans 4 et 5.

### Réglages

- **Réglages globaux** (TOML et fenêtre Réglages, nouvelle section « Partage ») :
  - destination par défaut ;
  - Fireshare : adresse, avec jeton, identifiant et mot de passe dans le Gestionnaire d'identification ;
  - visibilité par défaut ;
  - limite Discord ;
  - plafond de débit ;
  - liste des uploaders `.sxcu`.
- **Réglages de profil** (le reste suit l'héritage habituel) :
  - `upload_auto` (clips) ;
  - envoi automatique des captures (désactivé par défaut) ;
  - destination ;
  - moment de l'envoi ;
  - visibilité Fireshare ;
  - « retirer voix/micro ».
  Les noms exacts des clés sont au choix du builder.
- **Secrets** :
  - uniquement dans le Gestionnaire d'identification Windows, sous un nom propre à l'app ;
  - jamais dans le TOML, les journaux, les erreurs affichées ou les URL ;
  - l'interface ne les relit jamais en clair : elle affiche « enregistré » avec « Remplacer » et « Effacer ».

## Laissé au builder

- Le client HTTP (bloquant, léger, TLS intégré) et la façon de plafonner le débit.
- Le seuil et la taille des morceaux Fireshare. Comment reprendre un envoi par morceaux : vérifier si renvoyer un morceau
  déjà reçu est accepté.
- Mo ou Mio pour l'identifiant Fireshare, à vérifier dans `util.py` et à tester contre une valeur connue.
- Les paliers de résolution et de débit des copies (partage et Discord), dans les limites ci-dessus.
- La touche du raccourci « Partager ».
- Le schéma exact de la table de la file d'attente et les noms des clés de réglages.
- Le détail du sous-ensemble `.sxcu`.
- La limite actuelle de Discord et celle de catbox.moe, vérifiées au moment de construire.

## Vérification attendue

- **Tests unitaires (`clipper-upload`)** :
  - identifiant Fireshare (xxh3_128) contre une valeur calculée par Fireshare ;
  - analyse et refus des `.sxcu` ;
  - extraction de l'URL d'une réponse ;
  - calcul du débit et du palier de la copie Discord ;
  - logique de reprise et de classement des erreurs.
- **Tests sur un faux serveur HTTP local** :
  - envoi simple et par morceaux, 201, 409, 401, 429 avec `Retry-After`, 503 image ;
  - `exists` qui répond positif après plusieurs essais ;
  - connexion et mise en publique, cas MFA ;
  - plafond de débit mesuré ;
  - reprise après coupure.
- **Fireshare réel en Docker** (image officielle, spec V1), test ignoré par défaut :
  - envoi, lien, `exists`, page `/w/<id>` lisible sans session ;
  - publique et privée ;
  - capture d'écran avec et sans dossier d'images.
- **Aucun test automatique n'envoie de fichier vers catbox.moe ni vers un service public.** L'envoi réel vers catbox
  reste un essai manuel de l'utilisateur.
- **Base** : migration v2 → v3, file d'attente qui survit à un redémarrage.
- **Essais de l'utilisateur** (fiche `docs/benchmarks/2026-12-plan-6.md`) :
  - clip → lien Fireshare dans le presse-papier avec l'envoi automatique, en jeu ;
  - ping pendant un envoi limité ;
  - lien ouvert dans Firefox et dans Discord par un ami sans compte ;
  - Copier pour Discord puis Ctrl+V dans un salon et en message privé ;
  - catbox.moe ;
  - « retirer voix/micro » vérifié à l'écoute.
