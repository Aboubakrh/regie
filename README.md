# Régie

Studio de production vidéo pour créateur de contenu : script, plans, fichiers, montage et export au même endroit, avec le planning et les tâches. Les données et les vidéos restent sur tes PC et se synchronisent directement entre eux, sans cloud.

Le mode d'emploi complet est dans le [guide d'utilisation](docs/GUIDE.md), aussi disponible dans l'application.

## Produire une vidéo

1. Écris le script dans **Texte**, puis ouvre **Montage** et clique sur « Découper le script » : un plan par phrase, avec sa durée estimée.
2. Clique sur « Dossier ». Tout fichier enregistré dans ce dossier par un autre logiciel rejoint l'atelier dès qu'il est complet, et un rendu en cours s'affiche pendant son écriture.
   - `plan-03.mp4`, `scène 3.mov` ou `03_intro.png` rejoint seul le plan 3, s'il est vide.
   - Un son dont le nom contient `voix` devient la voix, s'il n'y en a pas encore.
   - Réenregistrer sous le même nom remplace l'ancienne version dans le montage.
3. Lis le montage à tout moment. Les plans qui manquent affichent leur texte.
4. « Exporter » produit une vidéo MP4 (720p à 4K, H.264 ou H.265), le son seul en MP3, ou un brouillon rapide, avec les sous-titres en SRT si tu veux.

L'atelier a 16 transitions, accepte des modèles importés (masques en noir et blanc, vidéos à fond noir, vert ou transparent), anime les sous-titres, et mélange autant de pistes son que tu veux. Chaque changement s'annule avec Ctrl + Z.

L'écran du PC s'enregistre directement sur un plan. On choisit la partie montrée, avec un zoom qui suit l'action, et on pose un visage, un logo ou une vidéo par-dessus. Une page **Image** règle la lumière, les couleurs (tables `.cube` comprises) et les effets ; une page **Son** a une table de mixage avec égaliseur, compression et volume visé en LUFS.

On peut aussi monter en lisant : la page **Paroles** écrit ce qui est dit, et supprimer une phrase coupe la vidéo. Le code s'anime à l'écran (frappe, surlignage, résultat), le cadre suit tout seul l'action ou le visage, une vidéo réussie sert de modèle à la suivante, et le même montage sort en vertical, en carré et en horizontal.

Le script se lit aussi en plein écran, comme un livre ou un prompteur, et la voix s'enregistre au micro pendant qu'il défile. La voix peut être traitée sans toucher à l'original, et Régie compose elle-même des musiques libres d'usage (techno, house, afro, trap, lo-fi, ambiance).

Un téléphone Android, en USB ou par Wi-Fi, filme les plans : son image s'affiche dans Régie, et chaque prise se place sur le plan choisi, sans rien installer sur le téléphone.

On peut dicter le script au lieu de l'écrire, en plusieurs langues, et créer les sous-titres d'une voix. La transcription utilise [Whisper](https://github.com/ggml-org/whisper.cpp) sur le PC, sans envoyer le son ailleurs. Son modèle (574 Mo) se télécharge depuis l'application, une seule fois.

Raccourcis : Espace (lecture), flèches (image par image, une seconde avec Maj), S (couper au curseur), Suppr, Ctrl + Z, Ctrl + Maj + Z, Ctrl + N.

## Lancer

Régie utilise [ffmpeg](https://ffmpeg.org) pour les miniatures et l'export. Le paquet Linux l'installe, et l'installateur Windows créé par GitHub le contient.

```bash
npm install
npm run tauri dev
```

`npm run dev` seul ouvre l'interface dans un navigateur avec des données d'exemple.

## Créer les paquets

- **Linux** : `npm run tauri build -- --bundles deb`
- **Windows, sur le PC Windows** : installer Node.js, Rust et les « Outils de génération C++ » de Visual Studio, puis `npm install` et `npm run tauri build -- --bundles nsis`. Il faut aussi CMake et LLVM pour la transcription, et installer à part ffmpeg (`winget install Gyan.FFmpeg`) et adb (`winget install Google.PlatformTools`)
- **Windows, sans rien installer** : GitHub le crée à chaque envoi sur `main` : onglet Actions, « Paquets », fichier `regie-windows`

## Relier deux PC

1. Ouvre Régie sur les deux PC, sur le même réseau. Sous Windows, autorise l'accès aux réseaux privés.
2. Sur le premier : Appareils, « Afficher un code ».
3. Sur le second : Appareils, « Associer », puis saisis le code.

Si le PC n'apparaît pas, utilise « Saisir une adresse ». Régie utilise le port TCP 47615, ou un autre s'il est occupé, et le port UDP 5353 pour la détection.

## Monter depuis un téléphone

Appareils, « Relier un téléphone », puis vise le code QR. La page est servie par le PC sur le port TCP 47616, seulement si un téléphone est accepté ou attendu. Chaque demande est signée avec une clé propre au téléphone, mais le trafic n'est pas chiffré : à réserver à son propre Wi-Fi.

## Envoyer des fichiers d'un PC à l'autre

Une fois les PC associés, ouvre **Transferts** et choisis des fichiers ou un dossier (sous Linux, tu peux aussi les glisser dans la fenêtre). Ils arrivent dans `Téléchargements/Régie` sur l'autre PC, sans rien écraser. Si l'autre PC est éteint, l'envoi part à son retour ; après une coupure, il reprend où il en était. Les liens symboliques sont ignorés.

## En arrière-plan

Fermer la fenêtre n'arrête pas Régie : elle continue à synchroniser, à transférer et à exporter. Elle démarre aussi avec la session, sans fenêtre. L'icône près de l'horloge permet de l'ouvrir ou de la quitter, et relancer l'application rouvre la fenêtre. Le réglage « Rester active en arrière-plan » se trouve dans **Paramètres**. Les deux PC doivent être allumés, session ouverte et hors veille.

## Architecture

```
src-tauri/src
  domain/          règles métier pures (fusion, plans, montage, routines, validation)
  application/     cas d'usage (espace de travail, studio, transferts, réglages) et interfaces
  infrastructure/  SQLite, coffre de fichiers, ffmpeg, dossiers surveillés, réseau
  interface/       commandes appelées par React
src
  domain/          types, dates, libellés
  data/            seul accès à Rust, cache et mises à jour en direct
  ui/              composants réutilisables, thème
  features/        un dossier par écran
```

**Synchronisation.** On peut relier autant de PC que voulu, deux à deux. Pour chacun, le partage des contenus se coupe séparément : il ne reste alors que l'envoi de fichiers. Chaque PC a sa base SQLite complète. Chaque champ porte une horloge logique : des champs différents modifiés hors ligne sont tous conservés, et le plus récent gagne sur un même champ. L'association utilise SPAKE2 avec un code à usage unique, les échanges sont chiffrés avec Noise.

**Fichiers.** Chaque fichier est rangé une seule fois, sous son empreinte SHA-256. Les textes se synchronisent d'abord, les vidéos ensuite sur une connexion séparée, avec reprise après une coupure et vérification de l'empreinte. Un fichier supprimé reste 30 jours dans une corbeille interne.

**Lecture.** Un petit serveur, limité à `127.0.0.1` et protégé par un jeton, fournit les vidéos à la fenêtre. Une version légère de chaque vidéo rend la lecture fluide ; l'export utilise toujours l'original.

## Tests

```bash
cd src-tauri && cargo test -- --include-ignored
```

Les tests ont besoin de ffmpeg. Ceux marqués `ignored` utilisent le vrai réseau local ou le modèle de transcription.

## Données

- Linux : `~/.local/share/com.aboubakrh.regie/regie.db`
- Windows : `%APPDATA%\com.aboubakrh.regie\regie.db`
- Fichiers des vidéos : sous-dossier `medias`, au même endroit
- Dossiers de travail : `Régie`, dans ton dossier Vidéos

La base et la clé d'association n'y sont pas chiffrées : protège ta session par un mot de passe.
