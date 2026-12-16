# Notes

## Ce qu'est cette page

Votre carnet : coordonnées bancaires, instructions, indices de mots de passe, idées. Les notes et les dossiers forment une arborescence de profondeur illimitée, et une note peut contenir ses propres notes imbriquées, comme dans Notion. Tout s'enregistre tout seul dès que vous arrêtez de taper.

## Ce que vous pouvez faire ici

- créer des dossiers et des notes et les imbriquer aussi profondément que vous le souhaitez ;
- écrire du texte mis en forme : titres, listes, listes de cases à cocher, tableaux, code, liens ;
- ajouter des photos, de l'audio, de la vidéo et d'autres fichiers directement dans le texte, ainsi qu'une bannière au-dessus du titre ;
- donner une icône à un dossier ou à une note — plus de 7 000 icônes au trait, avec recherche en ukrainien ou en anglais, ou n'importe quel emoji ;
- ajouter les éléments importants aux <kbd>Favoris</kbd> — ils restent toujours en haut à gauche ;
- relier les notes avec `[[Titre]]` et voir en bas quelles notes renvoient ici ;
- marquer les notes avec des `#étiquettes` et retrouver toutes les notes portant une étiquette ;
- retrouver vite une note par un mot de son titre ou de son texte ;
- créer des notes à partir de modèles (compte rendu de réunion, rapprochement) avec la date déjà remplie ;
- parcourir les versions précédentes d'une note et restaurer celle qu'il vous faut ;
- programmer un rappel pour une note — il apparaît à l'heure et ouvre la note ;
- importer des notes depuis Obsidian ou un autre dossier `.md`, et enregistrer toutes les notes en fichiers ordinaires ;
- placer une entrée de la discussion dans les notes d'un seul bouton ;
- mettre à la corbeille les éléments inutiles et les restaurer pendant 30 jours.

## Comment créer une note

1. Cliquez sur <kbd>Nouvelle note</kbd> en haut. Pour la créer dans un dossier ou une autre note, faites un clic droit dessus et choisissez <kbd>Nouvelle note à l'intérieur</kbd>.
2. Tapez un titre et appuyez sur <kbd>Entrée</kbd> : le curseur passe au texte.
3. Écrivez. Les boutons de mise en forme sont sur la barre sous le titre. Votre texte s'enregistre tout seul (« Enregistré » en haut à droite).

## Comment organiser les notes

1. Faites glisser une note avec la souris : sur une autre ligne — elle va à l'intérieur ; sur le bord haut ou bas d'une ligne — elle se place avant ou après.
2. Ou faites un clic droit (ou <kbd>⋯</kbd> sur la ligne) et choisissez <kbd>Déplacer vers…</kbd>.
3. Le même menu contient <kbd>Renommer</kbd>, <kbd>Changer l'icône</kbd>, <kbd>Ajouter aux favoris</kbd>, <kbd>Dupliquer</kbd>, <kbd>Mettre à la corbeille</kbd>.

## Comment retrouver une note

1. Appuyez sur <kbd>Ctrl+P</kbd> sur n'importe quelle page ou cliquez sur le champ <kbd>Rechercher dans les notes</kbd>.
2. Commencez à taper : les notes correspondantes apparaissent juste en dessous avec un extrait du texte et le dossier qui les contient.
3. Choisissez-en une avec <kbd>↑</kbd> <kbd>↓</kbd> et appuyez sur <kbd>Entrée</kbd>.

## Comment ajouter une photo, un audio, une vidéo ou un fichier

1. Faites glisser un fichier dans le texte de la note — ou cliquez sur le trombone de la barre au-dessus du texte et choisissez des fichiers. Vous pouvez aussi copier un fichier dans le gestionnaire de fichiers ou une image dans le navigateur et la coller dans le texte (<kbd>Ctrl+V</kbd>).
2. Une photo apparaît dans le texte, l'audio et la vidéo ont un bouton de lecture. Tout autre fichier (PDF, tableur) devient un lien : cliquez dessus pour l'ouvrir.
3. Pour en retirer un, cliquez sur l'image ou le lecteur et appuyez sur <kbd>Suppr</kbd>.

Fichiers jusqu'à 200 Mo. Dans le profil, les fichiers sont chiffrés avec les notes ; dans un dossier ordinaire, ils vont dans le sous-dossier `assets` et Obsidian les affiche.

## Comment ajouter une bannière

1. En haut de la note, cliquez sur <kbd>Bannière</kbd> et choisissez une image.
2. La bannière reste en place, vous ne pouvez donc pas la décaler par accident. Pour choisir la partie visible de l'image, survolez-la, cliquez sur <kbd>Repositionner</kbd>, faites glisser l'image vers le haut ou le bas et cliquez sur <kbd>Enregistrer la position</kbd> (ou <kbd>Annuler</kbd>).
3. Au même endroit : <kbd>Changer</kbd> — une autre image, <kbd>Retirer</kbd> — pas de bannière.

## Comment relier des notes

1. Dans le texte d'une note, tapez `[[` — une liste de notes apparaît.
2. Tapez une partie d'un titre, choisissez avec <kbd>↑</kbd> <kbd>↓</kbd> et appuyez sur <kbd>Entrée</kbd>. Si cette note n'existe pas encore, choisissez <kbd>Créer la note « … »</kbd>.
3. Cliquez sur un lien pour y aller. Un lien vers une note absente propose de la créer.
4. En bas de chaque note se trouve <kbd>Liens entrants</kbd> : les notes qui renvoient vers elle.

Vous avez renommé une note — les liens vers elle dans les autres notes se mettent à jour tout seuls (si seule cette note portait l'ancien titre). Obsidian comprend les mêmes liens `[[…]]`.

## Comment étiqueter des notes

1. Écrivez `#` suivi d'un mot sans espaces dans le texte : `#banque`, `#urgent`. Pour un sous-sujet, utilisez une barre oblique : `#travail/banque`.
2. L'étiquette est mise en évidence. Cliquez dessus — la recherche affiche toutes les notes portant cette étiquette.
3. Ou tapez `#` dans le champ <kbd>Rechercher dans les notes</kbd> : toutes vos étiquettes apparaissent avec le nombre de notes. `#travail` trouve aussi `#travail/banque`.

## Comment créer une note à partir d'un modèle

1. Cliquez sur <kbd>À partir d'un modèle</kbd> en haut (ou sur <kbd>À partir d'un modèle</kbd> dans le menu du clic droit d'un dossier — la note y sera placée).
2. Choisissez un modèle. Une nouvelle note apparaît avec son texte et son icône.
3. Pour transformer votre propre note en modèle, faites un clic droit dessus et choisissez <kbd>Enregistrer comme modèle</kbd>. Les modèles sont des notes ordinaires dans le dossier <kbd>Modèles</kbd> : modifiez-les ou supprimez-les là.
4. Les modèles peuvent contenir `{{date}}`, `{{time}}` et `{{title}}` — la date du jour, l'heure et le titre sont remplis automatiquement. Votre propre format de date : `{{date:DD.MM.YYYY}}`.

![Une nouvelle note à partir d'un modèle](../../img/notes-templates.png)

## Comment restaurer une version précédente

1. Ouvrez la note et cliquez sur <kbd>Historique</kbd> en haut à droite.
2. Les versions enregistrées avec leurs dates sont à gauche, l'aspect de la note à droite.
3. Choisissez-en une et cliquez sur <kbd>Restaurer cette version</kbd>. Le texte actuel n'est pas perdu — il va aussi dans l'historique.

Une version est conservée quand vous modifiez la note 5 minutes ou plus après l'enregistrement précédent, pour que la saisie continue n'encombre pas l'historique. Les 100 dernières versions sont conservées.

![Historique de la note](../../img/notes-history.png)

## Comment programmer un rappel pour une note

1. Ouvrez la note et cliquez sur <kbd>Rappeler</kbd> en haut à droite.
2. Choisissez le jour, l'heure et combien de temps à l'avance être prévenu — comme pour tout événement. Le titre est celui de la note ; vous pouvez le modifier.
3. Quand le rappel apparaît, cliquez sur <kbd>Note</kbd> — cette note précise s'ouvre. Dans l'<kbd>Agenda</kbd> et dans les événements du jour, un tel événement a un bouton en forme de feuille qui ouvre aussi la note.

## Comment placer une entrée de la discussion dans les notes

1. Dans la discussion, sous l'entrée, cliquez sur le bouton en forme de feuille — <kbd>Vers les notes</kbd>.
2. La note apparaît dans le dossier <kbd>Depuis la discussion</kbd> : son titre est la première ligne de l'entrée, fichiers compris. L'entrée de la discussion elle-même ne change pas.

## Comment changer une icône

1. Cliquez sur l'icône à côté du titre de la note (ou sur <kbd>Changer l'icône</kbd> dans le menu du clic droit).
2. Dans l'onglet <kbd>Icônes</kbd>, commencez à taper un mot en anglais : « money », « call », « cat » — l'ukrainien fonctionne aussi. La sélection vient en premier, puis les jeux complets Lucide et Tabler ; les boutons <kbd>Sélection</kbd>, <kbd>Lucide</kbd>, <kbd>Tabler</kbd> ne gardent qu'un seul jeu.
3. Pour un emoji, passez à l'onglet <kbd>Emoji</kbd> : recherche, groupes, et vos récents en premier.
4. <kbd>Sans icône</kbd> rétablit le dossier ou la feuille ordinaire.

## Comment importer des notes d'un autre dossier ou les enregistrer en fichiers

1. Cliquez sur <kbd>⋯</kbd> en haut à droite.
2. <kbd>Importer depuis un dossier…</kbd> — choisissez un dossier contenant des fichiers `.md` (par exemple, un coffre Obsidian). Les notes apparaissent dans un nouveau dossier <kbd>Import</kbd> daté — avec tous les sous-dossiers, photos et fichiers. Pour les placer dans un dossier précis, faites un clic droit dessus et choisissez <kbd>Importer ici…</kbd>. Le dossier choisi lui-même n'est pas modifié.
3. <kbd>Exporter vers un dossier…</kbd> — toutes les notes sont enregistrées en fichiers `.md` avec photos et fichiers dans un nouveau dossier « Workflowice — notes <date> » à l'intérieur de celui que vous choisissez. Ces fichiers ne sont pas chiffrés : conservez-les là où personne d'autre n'a accès.
4. <kbd>Ouvrir le dossier « Boîte de réception »</kbd> (disponible quand les notes sont conservées dans le profil) : déposez-y des fichiers `.md`, des dossiers qui en contiennent ou tout autre fichier (PDF, photos). Dès que vous ouvrez l'onglet <kbd>Notes</kbd> ou revenez à la fenêtre, l'application les reprend dans le dossier de notes <kbd>Boîte de réception</kbd>, les chiffre et supprime les originaux.

![Import, export et Boîte de réception](../../img/notes-import.png)

## Où sont conservées les notes

Par défaut — chiffrées dans le profil avec tout le reste. Dans <kbd>Paramètres</kbd> → <kbd>Notes</kbd>, vous pouvez choisir à la place un dossier ordinaire avec des fichiers `.md` : d'autres applications comme Obsidian peuvent alors les ouvrir. Elles n'y sont pas chiffrées. Lors du déplacement, les photos et fichiers des notes suivent, et les anciennes notes restent à l'ancien emplacement comme copie de secours.

## En cas de problème

- **« Les notes sont indisponibles pour le moment ».** Le dossier choisi est introuvable (par exemple, la clé USB n'est pas branchée) ou il est ouvert sur un autre ordinateur. Branchez le disque ou fermez l'application sur l'autre PC et cliquez sur <kbd>Réessayer</kbd>, ou choisissez un autre emplacement dans les paramètres.
- **Vous avez supprimé la mauvaise chose.** Juste après, appuyez sur <kbd>Annuler</kbd> dans le message en bas, ou ouvrez la <kbd>Corbeille</kbd> en bas de l'arborescence et cliquez sur <kbd>Restaurer</kbd>.
- **Vous avez modifié une note dans une autre application.** Revenez à la fenêtre de Workflowice : les modifications sont prises en compte toutes seules. Si vous aviez à ce moment des modifications non enregistrées dans cette note, une question apparaît en haut : <kbd>Garder la mienne</kbd> (votre texte remplace la version modifiée) ou <kbd>Prendre la version modifiée</kbd> (vos dernières modifications sont abandonnées).
- **L'historique est vide.** La note n'a pas encore été modifiée 5 minutes après un enregistrement précédent. L'historique se remplit tout seul avec le temps.
- **Un fichier de la Boîte de réception n'est pas apparu.** L'application attend quelques secondes que la copie d'un fichier se termine. Revenez à la fenêtre dans une minute.
- **Pas de modèles.** Cliquez sur <kbd>Créer le dossier « Modèles »</kbd> dans la fenêtre <kbd>À partir d'un modèle</kbd> et placez-y une note toute prête, ou utilisez <kbd>Enregistrer comme modèle</kbd> dans le menu d'une note.
- **Un lien propose de créer une note au lieu d'en ouvrir une.** La note visée a été renommée ou supprimée. Cliquez sur le lien — l'application propose de créer une note avec ce titre — ou corrigez le titre dans le lien.
