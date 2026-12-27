# Guide d'utilisation de Régie

## Démarrer

Régie t'accompagne de l'idée à la vidéo publiée : tu écris, tu découpes en plans, tu ranges les fichiers, tu assembles, puis tu publies. Tout reste sur tes PC, sans compte ni cloud.

1. Clique sur **Nouveau contenu**, ou appuie sur Ctrl + N.
2. Donne un titre, une plateforme, un format et, si tu veux, une date.
3. Écris l'accroche et le script dans l'onglet **Texte**. La durée à l'oral s'affiche pendant que tu écris.

Tout s'enregistre seul. Après une suppression, un bouton **Annuler** reste affiché quelques secondes.

## Produire une vidéo

1. Ouvre la vidéo, puis l'onglet **Atelier**.
2. Clique sur **Découper le script** : tu obtiens un plan par phrase, avec sa durée estimée.
3. Ajoute tes fichiers avec **Importer**, ou travaille dans le dossier de la vidéo avec **Dossier**.
4. Place chaque fichier sur son plan, ajoute la voix et la musique, puis lance la lecture.
5. **Brouillon** assemble vite, même s'il manque des plans. **Assembler la vidéo** produit le fichier final.

### Le dossier de la vidéo

Tout ce que tu enregistres dans ce dossier avec un autre logiciel arrive dans l'atelier dès que le fichier est complet.

- `plan-03.mp4` ou `scène 3.mov` va seul sur le plan 3, s'il est vide.
- Un son dont le nom contient `voix` devient la voix.
- Le même nom de fichier remplace l'ancienne version dans le montage.

### Régler le montage

- Glisse un plan pour changer l'ordre, et son bord droit pour changer sa durée.
- Clique sur un plan ou un son pour ouvrir ses réglages : cadrage, volume, point de départ.
- **Caler les plans sur la voix** ajuste toutes les durées pour finir en même temps que la voix.

La vidéo finale se range dans le sous-dossier `Montages`.

## Organiser ton travail

- **Production** montre les vidéos en cours et ce qui manque à chacune.
- **Semaine** affiche le planning. Glisse un contenu sur un autre jour pour le déplacer.
- **Contenus** contient tout, avec une recherche dans les titres et les scripts.
- **Tâches** sert à tout le reste : clients, études, administratif.
- **Routines** crée des idées ou des tâches chaque semaine, au jour choisi.
- **Revenus** rassemble tes liens, tes guides et tes offres.

## Relier tes PC

Les PC doivent être sur le même réseau, avec Régie installée sur chacun.

1. Sur le premier PC, ouvre **Appareils** et clique sur **Afficher un code**.
2. Sur le second, clique sur **Associer** à côté du nom du premier, puis saisis le code.
3. Si les deux PC sont à toi, coche **Partager aussi mes contenus** sur chacun.
4. Si le PC n'apparaît pas, utilise **Saisir une adresse** avec celle affichée sur l'autre PC.

Tu peux associer autant de PC que tu veux, un par un. Ils communiquent directement entre eux, sans serveur.

### Choisir ce que chaque PC reçoit

Pour chaque PC, la case **Partager mes contenus** décide de ce qui circule.

- Cochée : vos contenus, tâches et vidéos sont les mêmes sur les deux PC. À réserver à tes propres PC.
- Décochée : ce PC sert seulement à envoyer et recevoir des fichiers.

Le partage a lieu seulement si la case est cochée des deux côtés. La décocher arrête les échanges, mais n'efface pas ce qui a déjà été copié.

## Envoyer des fichiers

1. Ouvre **Transferts** et choisis le PC qui doit recevoir, ou **Tous les PC**.
2. Clique sur **Envoyer des fichiers** ou **Envoyer un dossier**. Sous Linux, tu peux aussi les glisser dans la fenêtre.

Les fichiers arrivent dans le dossier de réception de l'autre PC, et rien n'est jamais écrasé. Si l'autre PC est éteint, l'envoi part à son retour. Après une coupure, il reprend là où il en était.

## Laisser Régie en arrière-plan

Fermer la fenêtre n'arrête pas Régie : la synchronisation, les transferts et l'assemblage continuent. L'icône près de l'horloge sert à l'ouvrir ou à la quitter. Les PC doivent être allumés, session ouverte et hors veille.

## Personnaliser

Dans **Paramètres**, tu choisis :

- le thème, la police et la taille du texte ;
- l'écran d'ouverture et les choix par défaut d'un nouveau contenu ;
- la vitesse de parole, les images par seconde et la qualité des vidéos ;
- les dossiers utilisés, l'arrière-plan et les notifications.

Ces réglages sont propres à chaque PC.

## Raccourcis

- **Ctrl + N** : nouveau contenu
- **Ctrl + +**, **Ctrl + −**, **Ctrl + 0** : taille du texte
- **Espace** : lire ou mettre en pause, dans l'atelier
- **Flèches** : avancer d'une image, ou d'une seconde avec Maj
- **Suppr** : retirer le plan ou le son sélectionné

## Résoudre un problème

### L'autre PC n'apparaît pas

Vérifie que Régie est ouverte sur les deux PC et qu'ils sont sur le même réseau, pas sur un Wi-Fi invité. Sous Windows, autorise Régie sur les réseaux privés. Sinon, utilise **Saisir une adresse**.

### Un transfert reste en attente

L'autre PC est éteint, en veille, ou utilise une version plus ancienne. Mets la même version sur tous tes PC.

### L'assemblage est refusé

Un plan n'a pas encore d'image. Complète-le, ou fais un **Brouillon** en attendant.

### Protéger tes données

Copie de temps en temps le dossier de données de Régie, application quittée. Sous Linux : `~/.local/share/com.aboubakrh.regie`. Sous Windows : `%APPDATA%\com.aboubakrh.regie`. Ce dossier n'est pas chiffré : protège ta session par un mot de passe.
