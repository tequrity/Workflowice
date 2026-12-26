# Flow

## Ce qu'est cette page

C'est ici que travaillent les agents IA : Claude Code, OpenCode, Gemini CLI, Codex ou n'importe quelle commande à vous. Chaque **canal** est un agent dans un vrai terminal, qui tourne dans un dossier de projet. À gauche se trouve la carte « Canaux », au milieu le terminal du canal sélectionné avec son nom et son dossier au-dessus. À droite, les métriques de l'agent (« Jetons », « Semaine », « Contrôles ») et en dessous votre dossier « Projets » avec son propre défilement.

## Ce que vous pouvez faire ici

- parler à l'agent dans une fenêtre de discussion au style de l'application, ou passer à son terminal (<kbd>Discussion</kbd> / <kbd>Terminal</kbd> au-dessus de l'agent) ;
- lancer un agent dans un dossier de projet avec ▶ et l'arrêter avec ■ ;
- garder plusieurs canaux actifs et passer de l'un à l'autre avec <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> ;
- fermer un canal avec sa croix, un clic du milieu ou le menu du clic droit ; renommer un canal ;
- ouvrir des terminaux ordinaires (l'icône de terminal dans la carte « Canaux », ou un clic du milieu sur un espace vide de la liste des canaux) ;
- voir à droite combien de jetons l'agent a utilisés aujourd'hui, sur 7 ou 30 jours, quelle part de son entrée venait du cache (l'anneau) et comment le travail s'est déroulé jour après jour ;
- voir où un agent a écrit quelque chose pendant que vous étiez ailleurs (point bleu) et où il **vous attend** (point jaune + notification) ;
- voir l'état git de chaque projet : les fichiers non commités et, séparément pour chaque serveur (GitHub, Forgejo…), si tout est poussé ;
- créer des dossiers et des notes `.md` dans le dossier des projets, les renommer ou les mettre à la corbeille ;
- démarrer une nouvelle session avec l'agent, reprendre n'importe quelle session précédente ou compacter une longue conversation — dans le menu du canal ⋯ ;
- coller dans la conversation une capture d'écran, une vidéo ou n'importe quel fichier — <kbd>Ctrl+V</kbd> ou en le glissant sur la fenêtre de l'agent ;
- transférer une conversation d'un agent à un autre, y compris depuis ChatGPT, Claude.ai ou Gemini ;
- ouvrir des fichiers `.md` (un plan, `README.md`, `PLAN.md`) dans l'éditeur, ici même.

## Comment commencer à travailler sur un projet

1. À droite, appuyez sur <kbd>Choisir le dossier des projets</kbd> et choisissez le dossier qui contient vos projets (une seule fois ; modifiable dans Paramètres → Flow).
2. Appuyez sur ▶ <kbd>Démarrer</kbd> à côté d'un projet. Un canal portant le nom du dossier apparaît et l'agent y démarre.
3. Parlez à l'agent dans le terminal comme d'habitude. Si vous avez déjà parlé à Claude dans ce dossier, la conversation continue.
4. Pour arrêter l'agent, appuyez sur ■ <kbd>Arrêter</kbd> à côté du projet ou en haut du canal. Tout ce que l'agent a lancé (serveurs de développement, commandes en arrière-plan) s'arrête avec lui — sous Linux comme sous Windows. L'écran reste affiché jusqu'au prochain démarrage du canal.

## Comment fermer un canal

1. Survolez un canal dans la liste de gauche — une croix apparaît à la place de son numéro.
2. Cliquez sur la croix. Ou faites un clic du milieu sur le canal, ou clic droit → <kbd>Fermer</kbd>.
3. Si quelque chose tourne dans le canal, l'application demande d'abord — appuyez sur <kbd>Arrêter et fermer</kbd>. L'agent ou le terminal s'arrête et le canal disparaît de la liste.

La conversation avec l'agent n'est pas perdue : ▶ à côté du projet à droite ouvre un nouveau canal et Claude reprend la même conversation.

Le clic droit sur un canal propose aussi <kbd>Renommer</kbd>, <kbd>Arrêter</kbd> ou <kbd>Démarrer</kbd>, ainsi que <kbd>Paramètres du canal</kbd>.

![Menu du canal](../../img/flow-channel-menu.png)

## Comment ouvrir un terminal ordinaire

1. Dans la carte « Canaux », appuyez sur l'icône de terminal à côté de <kbd>+</kbd>. Ou faites un clic du milieu sur un espace vide de la liste des canaux.
2. « Terminal 1 » (puis 2, 3…) apparaît dans la liste, déjà ouvert dans votre dossier personnel.
3. C'est votre shell habituel avec vos réglages : zsh lit `~/.zshrc`, bash ses propres fichiers, exactement comme le terminal du système.
4. Renommez-le avec clic droit → <kbd>Renommer</kbd>. Fermez-le comme n'importe quel canal (croix, clic du milieu, menu).

Le terminal tourne dans tmux comme les agents : fermer l'application ne l'arrête pas. Le temps passé dans un terminal ne compte pas comme travail des agents.

![Terminal dans Flow](../../img/flow-terminal.png)

## Comment créer un canal vous-même

1. Dans la carte « Canaux », appuyez sur <kbd>+</kbd> (<kbd>Nouveau canal</kbd>).
2. Saisissez un nom, appuyez sur <kbd>Choisir un dossier</kbd> et choisissez un agent.
3. Pour <kbd>Commande personnalisée</kbd>, tapez une commande (par exemple `npm run dev`) ou laissez vide pour un terminal ordinaire.
4. Appuyez sur <kbd>Enregistrer</kbd>, puis sur <kbd>Démarrer</kbd>.

Modifiez un canal avec ⚙ en haut de celui-ci ou par un double-clic dans la liste. Faites glisser les canaux pour les réordonner : une ligne bleue montre où le canal va se placer.

## Comment travailler avec les fichiers du projet

1. Cliquez sur un dossier à droite pour le développer.
2. Clic droit ou <kbd>⋯</kbd> : <kbd>Nouveau dossier</kbd>, <kbd>Nouvelle note .md</kbd>, <kbd>Renommer</kbd>, <kbd>Mettre à la corbeille</kbd>.
3. Cliquez sur un fichier `.md` pour l'ouvrir au milieu ; il s'enregistre tout seul. Revenez avec <kbd>Retour au terminal</kbd>.

## Comment voir ce qui est poussé

Les marques git sont sous le nom du canal et dans l'en-tête du terminal. Survolez-les pour voir les détails.

- <kbd>✎3</kbd> — 3 fichiers modifiés ou ajoutés et non commités ;
- <kbd>origin ✓</kbd> — le serveur `origin` a tout ;
- <kbd>forgejo ↑2</kbd> — 2 commits pas encore poussés vers `forgejo` ; « tag » — un tag (par ex. une nouvelle version) n'est pas poussé ;
- <kbd>origin ↓</kbd> — le serveur a des commits plus récents que vous ;
- <kbd>forgejo ⚠</kbd> (en pointillés) — le serveur n'a pas répondu en 10 secondes (éteint ou pas de réseau).

Le projet à droite n'a qu'une seule marque : la plus importante d'entre elles. Les serveurs sont vérifiés toutes les 5 minutes, quand vous revenez à la fenêtre, après la fin d'un agent et avec le bouton ↻ à côté des marques. L'application ne fait que lire l'état des serveurs et ne modifie jamais vos dépôts.

## Comment parler à l'agent dans la discussion

Les canaux Claude Code, Codex, Gemini CLI et OpenCode s'ouvrent sous forme de discussion : vos messages à droite, les réponses de l'agent en texte, et ce qu'il a fait (lu, modifié, exécuté) en lignes courtes. Cliquez sur une ligne pour voir la modification dans le fichier ou la sortie de la commande.

1. Écrivez un message en bas et appuyez sur <kbd>Entrée</kbd> (<kbd>Maj+Entrée</kbd> pour une nouvelle ligne).
2. Un fichier : le trombone, <kbd>Ctrl+V</kbd>, ou déposez-le sur la discussion.
3. Pendant que l'agent travaille, ce qu'il fait s'affiche au-dessus de la zone de saisie ; <kbd>Arrêter la réponse</kbd> l'interrompt.
4. Quand l'agent demande une autorisation ou propose un choix, la carte <kbd>L'agent vous attend</kbd> apparaît avec son écran et des boutons de touches (1, 2, 3, flèches, <kbd>Entrée</kbd>, <kbd>Échap</kbd>). Pour tout le reste, <kbd>Ouvrir le terminal</kbd>.
5. Le sélecteur <kbd>Discussion</kbd> / <kbd>Terminal</kbd> au-dessus de l'agent montre le même agent et la même conversation ; l'application retient le choix pour chaque canal.

![Discussion avec un agent](../../img/flow-chat.png)

L'agent travaille exactement comme dans le terminal, avec votre connexion et ses propres réglages : la discussion lit l'historique de conversation que l'agent tient lui-même et tape vos messages dans son terminal.

![L'agent vous attend](../../img/flow-chat-waiting.png)

## Quand un agent vous attend

Si un agent a terminé ou demande une autorisation pendant que vous êtes dans un autre canal, une autre page ou une autre fenêtre, le point du canal devient jaune, un son retentit, une notification système apparaît et l'application clignote dans la barre des tâches. La marque disparaît dès que vous ouvrez le canal.

- Désactivez les notifications dans Paramètres → Flow ; choisissez le son dans Paramètres → Notifications (<kbd>Silencieux</kbd> pour le couper).
- L'application considère qu'un agent attend quand il fait sonner la cloche du terminal, ou quand il a travaillé puis s'est tu pendant 10 secondes.

Le nombre d'agents qui vous attendent est visible depuis les autres pages aussi : un nombre jaune à côté de <kbd>Flow</kbd> dans le menu de gauche. Un point rouge à cet endroit signifie qu'un agent s'est terminé avec une erreur et que vous n'avez pas encore ouvert le canal.

Les agents tournent dans tmux (s'il est installé) : fermez la fenêtre ou verrouillez le profil et l'agent continue de travailler ; quand vous rouvrez l'application, le canal se rattache à la même session. Recharger la fenêtre (<kbd>F5</kbd>) n'interrompt pas non plus les agents.

Après l'arrêt de l'ordinateur (ou une coupure de courant), ou sans tmux après la fermeture de l'application, les canaux qui tournaient redémarrent d'eux-mêmes dès que vous vous connectez et reprennent leur conversation. Les canaux que vous avez arrêtés avec <kbd>Arrêter</kbd>, ou dont l'agent s'est terminé de lui-même (par ex. `/exit`), ne sont pas restaurés. Pour désactiver : « Paramètres → Flow → Restaurer les agents après un redémarrage ».

## Travailler avec les agents d'un autre ordinateur

Sur le téléphone ou un autre PC, Flow montre les canaux de votre ordinateur : les mêmes agents et les mêmes conversations, pas une copie. Les agents eux-mêmes tournent sur cet ordinateur.

1. Sur le PC des agents : Paramètres → **Accès à Flow** → activez l'accès → <kbd>Connecter un appareil</kbd>.
2. Sur le téléphone ou l'autre PC : <kbd>Flow</kbd> → <kbd>Ajouter un ordinateur</kbd>. Avec le téléphone, scannez le code ; sur un PC, saisissez l'adresse et le code.
3. Comparez les quatre mots sur les deux écrans. S'ils sont identiques, choisissez le niveau d'accès sur le PC et appuyez sur <kbd>Les mots correspondent, autoriser</kbd>. S'ils diffèrent, annulez.
4. Sur le téléphone, confirmez que c'est vous avec l'empreinte ou le verrouillage de l'écran. Il redemande après 15 minutes sans activité et au moins toutes les 8 heures.
5. Choisissez un canal. Sur le téléphone, ceux qui vous attendent sont en premier ; <kbd>Oui</kbd>, <kbd>Non</kbd>, <kbd>Esc</kbd> et <kbd>Ctrl+C</kbd> sont au-dessus du champ, le terminal et les fichiers en haut. Sur un PC, les canaux des autres ordinateurs sont sous les vôtres, et un cadre prune rappelle où vont vos mots.

![Un canal d'un autre ordinateur sur un PC](../../img/flow-remote.png)

![Flow sur le téléphone](../../img/phone-flow.png)

Bon à savoir :

- Les deux appareils doivent être sur le même réseau ou dans votre VPN. Il n'y a pas d'accès par internet sans VPN.
- Après un redémarrage de ce PC, quelqu'un doit y ouvrir le profil.
- Tant que l'agent pose une question, le champ de message est verrouillé, pour qu'un message ne devienne pas une réponse par accident.
- Si l'agent permet de choisir plusieurs options, les numéros ne font que les cocher. Quand tout est coché, appuyez sur <kbd>Envoyer le choix</kbd>.
- Les fichiers joints sont envoyés à cet ordinateur.
- Les notifications d'un agent qui attend n'arrivent que lorsque l'application est ouverte.
- Avec le niveau « Lecture seule », vous pouvez regarder mais pas écrire.

## Comment choisir si Claude Code demande l'autorisation

Normalement, Claude Code demande dans le terminal avant d'exécuter une commande ou de modifier un fichier (ses propres réglages décident quand exactement). Dans un nouveau profil, l'application n'y change rien. Pour qu'il travaille sans demander :

1. Ouvrez <kbd>Paramètres</kbd> → <kbd>Agents</kbd> et activez <kbd>Laisser Claude Code travailler sans demander d'autorisation</kbd> sur la carte Claude Code.
2. Arrêtez le canal, puis relancez-le.

**Attention :** Claude Code est alors lancé avec `--dangerously-skip-permissions`. Il exécute n'importe quelle commande et modifie ou supprime tout fichier accessible à votre compte, sans rien demander. Le texte qu'il lit dans un projet ou sur une page web peut aussi influencer ses actions.

Les autres agents sont lancés sans option de ce genre et suivent leurs propres réglages.

## Comment travailler avec votre agent personnel

L'agent personnel travaille avec un modèle sur votre ordinateur ou votre serveur (comment le lancer : [Paramètres](Settings.md#comment-lancer-votre-agent-personnel-sur-votre-propre-modèle)). Au lieu d'un terminal, le canal affiche une conversation dessinée par l'application elle-même.

![Agent personnel dans Flow](../../img/flow-local.png)

1. Créez un canal (ou ouvrez ⚙ d'un canal existant) et choisissez l'agent <kbd>Agent personnel</kbd>.
2. Écrivez la tâche et appuyez sur <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> commence une nouvelle ligne).
3. L'agent liste, lit et parcourt lui-même les fichiers du dossier du canal ; chaque action s'affiche sous la réponse, cliquez dessus pour voir le résultat.
4. Avant de modifier un fichier, l'agent montre les modifications (en rouge : ce qu'il retire, en vert : ce qu'il ajoute), et avant d'exécuter une commande, la commande. Appuyez sur <kbd>Autoriser</kbd> ou <kbd>Refuser</kbd>, ou autorisez ces actions pour le reste de la conversation.
5. <kbd>Arrêter</kbd> interrompt la réponse en cours. <kbd>Nouvelle conversation</kbd> repart de zéro, et les précédentes restent dans la liste au-dessus de la conversation : choisissez-en une pour y revenir. La corbeille à côté supprime la conversation ouverte.

L'agent reste dans le dossier du canal. En bas, vous voyez quelle part de la mémoire de la conversation est utilisée et à quelle vitesse le modèle écrit. Quand la mémoire est pleine, les parties les plus anciennes de la conversation sont raccourcies d'elles-mêmes. Les conversations sont conservées chiffrées dans le profil.

Les conversations appartiennent au projet, pas au canal : elles s'affichent dans chaque canal du même dossier et, si la synchronisation des conversations est activée, aussi dans le canal de ce projet sur votre autre ordinateur ([comment l'activer](Settings.md#comment-synchroniser-les-conversations-de-lagent-personnel-entre-vos-ordinateurs)). Le projet est reconnu d'après le dépôt git (son adresse `origin`) ou, sans git, d'après le nom du dossier. Si le dossier porte un autre nom sur l'autre ordinateur, saisissez le même <kbd>Projet des conversations</kbd> dans le ⚙ du canal sur les deux. Une conversation poursuivie sur deux ordinateurs alors qu'ils ne pouvaient pas se voir devient deux : la seconde est marquée « branche d'un autre ordinateur ».

## Comment coller une commande toute prête

1. Dans l'en-tête du canal, cliquez sur <kbd>Commandes</kbd>.
2. Choisissez une commande — le texte va dans le terminal de l'agent (et est envoyé aussitôt si c'est configuré ainsi).
3. Vos propres commandes — <kbd>Modifier les commandes…</kbd> dans le même menu (ouvre « Paramètres → Flow »).

## Comment démarrer une nouvelle session ou reprendre une session précédente

Les longues conversations fatiguent les agents : ils s'embrouillent et inventent plus souvent. Mieux vaut alors démarrer une nouvelle session — l'ancienne ne disparaît pas.

1. Cliquez sur ⋯ à côté du nom du canal (ou faites un clic droit sur le canal).
2. Choisissez <kbd>Nouvelle session</kbd> — l'agent redémarre avec une conversation vierge. S'il est en train de travailler, l'application demande d'abord.
3. Pour revenir à une session précédente — <kbd>Reprendre une session…</kbd> : la liste affiche pour chacune son titre (les premiers mots de la conversation), sa date et sa taille. Cliquez sur celle qu'il vous faut.
4. Vous ne voulez pas perdre la conversation, mais l'agent commence déjà à divaguer — <kbd>Compacter la conversation</kbd> : l'agent se résume lui-même ce qui s'est passé.

Quand une conversation devient longue, une barre discrète avec les mêmes boutons apparaît au-dessus du terminal ; masquez-la avec ✕.

![Choisir une session](../../img/flow-session-menu.png)

Le même menu propose <kbd>Copier l'ID de session</kbd> (pour ouvrir cette conversation dans un terminal ordinaire), <kbd>Ouvrir le dossier du projet</kbd> et <kbd>Dupliquer le canal</kbd> — un second agent dans le même dossier.

## Comment coller une capture d'écran, une vidéo ou n'importe quel fichier

1. Copiez une capture d'écran (ou un fichier dans le gestionnaire de fichiers).
2. Cliquez dans le terminal de l'agent et appuyez sur <kbd>Ctrl+V</kbd> — ou glissez simplement le fichier sur la fenêtre de l'agent.
3. Le chemin du fichier apparaît dans la ligne de saisie de l'agent — ajoutez ce qu'il faut en faire et envoyez.

Tout fichier convient : HTML, CSS, un tableur, un PDF, une archive. L'agent le lit lui-même. D'une vidéo, l'application extrait en plus 8 images — les agents savent regarder des images, pas des vidéos. Les fichiers collés sont rangés dans le dossier propre de l'application et supprimés d'eux-mêmes au bout de 7 jours.

## Comment transférer une conversation à un autre agent

1. Dans le menu du canal ⋯, choisissez <kbd>Exporter la conversation…</kbd>, cliquez sur la conversation et choisissez un dossier. Un dossier avec la conversation y apparaît : `conversation.md` (toute la conversation en texte), `media/` (images, son, vidéo) et `original/` (le fichier propre à l'agent).
2. Dans le canal d'un autre agent — <kbd>Importer une conversation…</kbd> et choisissez `conversation.md` dans ce dossier. L'agent reçoit la conversation et la poursuit.
3. Importée dans le même agent (par exemple sur un autre ordinateur), la conversation est restaurée exactement comme elle était.

**Depuis ChatGPT, Claude.ai ou Gemini.** Téléchargez d'abord vos données dans le service lui-même :

- ChatGPT — « Paramètres → Gestion des données → Exporter les données », l'archive arrive par e-mail ;
- Claude.ai — « Paramètres → Confidentialité → Exporter les données » ;
- Gemini — [Google Takeout](https://takeout.google.com), uniquement « Mon activité » → « Applications Gemini » (le JSON est plus fiable que le HTML).

Ensuite, dans un canal — <kbd>Importer une conversation…</kbd>, choisissez le `.zip` téléchargé et cliquez sur la conversation dans la liste.

Ce qui est transféré : ChatGPT — texte, images et son ; Claude.ai — texte et contenu des documents joints (son archive ne contient pas les images, seulement leurs noms) ; Gemini — requêtes, réponses et fichiers joints. Gemini conserve des requêtes isolées plutôt que des conversations : l'application les regroupe d'après le lien de la conversation et, à défaut, d'après l'heure (une pause de plus de 30 minutes commence une nouvelle conversation).

> Un export, ce sont de simples fichiers non chiffrés. Avant de les transmettre, vérifiez qu'ils ne contiennent ni mots de passe ni clés.

## Comment ouvrir un terminal à côté de l'agent

1. L'agent doit tourner dans tmux. Dans l'en-tête du canal, cliquez sur le bouton de division.
2. Choisissez <kbd>Terminal à droite</kbd> ou <kbd>Terminal en bas</kbd> — un shell s'ouvre dans le dossier du projet.
3. Passez d'une partie à l'autre avec la souris. Fermez-le avec `exit` ; l'agent continue de travailler.

## Comment voir ce que l'agent a modifié

1. Dans l'en-tête du canal, cliquez sur <kbd>Modifications</kbd>.
2. En haut — le commit à partir duquel les modifications sont comptées et le nombre de commits faits par l'agent ; en dessous — les fichiers (`+` lignes ajoutées, `−` supprimées, « nouveau » — pas encore dans git).
3. Cliquez sur un fichier pour développer ou réduire ses modifications. Fermez avec ✕.

![Modifications de cette session](../../img/flow-diff.png)

Le point de départ est l'état du dossier au dernier démarrage de l'agent. C'est en lecture seule : rien n'est annulé.

## Combien coûte un agent

D'un coup d'œil — à droite, sans aucun clic : la carte « Jetons » affiche les nouveaux jetons (ce que l'agent a lu pour la première fois et écrit), la sortie, ce qui a été relu depuis le cache et le montant pour la période choisie dans « Contrôles » (<kbd>Aujourd'hui</kbd>, <kbd>7 jours</kbd>, <kbd>30 jours</kbd>), et l'anneau montre quelle part de l'entrée l'agent a lue depuis le cache (plus elle est grande, moins c'est cher). Le relu depuis le cache, c'est toute la conversation que l'agent relit avant chaque réponse : cela atteint facilement des dizaines de millions par jour mais coûte dix fois moins cher, ce n'est donc pas ajouté aux jetons. « Semaine » affiche les nouveaux jetons pour chacun des 7 derniers jours, la barre d'aujourd'hui est la dernière. Les chiffres se mettent à jour toutes les deux minutes.

En détail :

1. Dans la carte « Contrôles » à droite, cliquez sur <kbd>Coûts</kbd>.
2. Choisissez une période : <kbd>Aujourd'hui</kbd>, <kbd>7 jours</kbd> ou <kbd>30 jours</kbd>.
3. Vous voyez le total, les jetons par jour et par modèle. Les prix des modèles se modifient dans « Paramètres → Flow → Prix des modèles ».

![Coûts des agents](../../img/flow-costs.png)

Pour l'instant, les coûts ne sont comptés que pour Claude Code. Avec un abonnement Pro/Max, les jetons ne sont pas facturés — c'est une estimation aux prix de l'API.

## Comment retrouver quelque chose dans les conversations avec les agents

1. Cliquez sur le champ <kbd>Rechercher dans les conversations</kbd> dans la carte du haut ou appuyez sur <kbd>Ctrl+Maj+F</kbd> (fonctionne aussi dans le terminal).
2. Tapez un mot ou une phrase — à partir de 2 caractères. La casse n'a pas d'importance.
3. La liste montre qui l'a dit (<kbd>Vous</kbd> ou <kbd>Agent</kbd>), le projet et l'heure. Choisissez une ligne avec ↑↓ et appuyez sur <kbd>Entrée</kbd> (ou cliquez).
4. La conversation s'ouvre au centre à l'endroit trouvé, les correspondances surlignées. Fermez avec ✕.

![Rechercher dans les conversations](../../img/flow-search.png)

La recherche porte sur toutes les conversations avec Claude Code sur cet ordinateur, même si les journaux des conversations sont désactivés. La première recherche peut prendre une seconde.

## Comment est compté le temps de travail de l'agent

Pendant qu'un agent travaille ou que vous lui écrivez, la discussion affiche le minuteur en cours de la tâche « canal · agent ». Si l'agent et vous restez silencieux plus de 5 minutes, le minuteur s'arrête à la dernière action et redémarre quand le travail reprend. Une tâche par canal et par jour.

- Ce temps n'apparaît pas dans le rapport, qui porte sur votre propre travail. Le temps, les commits et les dépenses de chaque canal sont dans <kbd>Statistiques</kbd> → <kbd>Agents</kbd>.
- Vous ne voulez pas compter ce canal aujourd'hui — cliquez sur « Terminer » sur sa tâche dans la discussion.
- Pour désactiver complètement — « Paramètres → Flow → Suivre le temps de travail des agents ».

## Comment copier une longue réponse de l'agent

La sélection dans le terminal lui-même ne dépasse pas l'écran visible, si bien qu'une longue sortie n'était copiée qu'en partie. Pour tout prendre :

1. Cliquez sur <kbd>Texte du canal</kbd> (l'icône de copie au-dessus du terminal).
2. Une fenêtre s'ouvre avec tout l'historique du canal en texte brut, défilée jusqu'en bas — au plus récent.
3. Sélectionnez à la souris ce qu'il faut (on peut défiler pendant la sélection) — c'est copié aussitôt ; ou cliquez sur <kbd>Tout copier</kbd>.
4. <kbd>Échap</kbd> ou <kbd>Fermer</kbd> — retour au terminal.

Les longues lignes de ce texte ne sont pas coupées par la largeur de l'écran, et les tableaux de l'agent deviennent de vrais tableaux une fois collés dans le chat.

## Touches dans le terminal

- <kbd>Ctrl+C</kbd> fonctionne comme dans n'importe quel terminal : il interrompt l'agent ;
- <kbd>Ctrl+Maj+C</kbd> copie la sélection, <kbd>Ctrl+V</kbd> ou <kbd>Ctrl+Maj+V</kbd> colle ;
- le bouton du milieu de la souris colle ce que vous avez sélectionné en dernier (ici ou dans une autre application) — une fois ; le bouton droit ne colle rien dans le terminal ;
- <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> changent de canal, <kbd>F1</kbd> ouvre cette aide.
- Faire défiler la sortie : molette de la souris ou <kbd>Pg préc</kbd> / <kbd>Maj+Pg préc</kbd> ; <kbd>Pg suiv</kbd> ou <kbd>q</kbd> vous ramène en bas. Dans Claude Code et les autres programmes plein écran qui gèrent eux-mêmes la souris, c'est le programme qui défile.
- Commencez à taper alors que l'historique est remonté — le terminal revient en bas et le texte va au programme.
- <kbd>Commandes</kbd>, <kbd>Modifications</kbd> et <kbd>Coûts</kbd> n'existent que dans les canaux d'agent, pas dans un terminal ordinaire.

## En cas de problème

- **Claude Code est sombre dans le thème clair** (vos messages s'affichent comme une barre gris foncé). L'application lance Claude Code avec le même thème que le sien — clair ou sombre — en gardant votre variante (par exemple, adaptée au daltonisme). L'agent prend son thème au démarrage ; s'il a été lancé avec un autre thème (avant une mise à jour ou un changement de thème), une barre avec <kbd>Redémarrer</kbd> apparaît au-dessus du terminal — appuyez dessus ; la conversation continue.

- **Des mots que vous n'avez pas envoyés sont apparus dans une conversation avec un agent** (par exemple, des noms de boutons d'une autre page). Un collage n'atteint l'agent que juste après une action de votre part dans le terminal — clic du milieu, <kbd>Ctrl+V</kbd>, <kbd>Ctrl+Maj+V</kbd> ou <kbd>Maj+Inser</kbd>. Si de tels mots apparaissent encore, signalez ce que vous avez fait juste avant et envoyez le journal (<kbd>Paramètres</kbd> → <kbd>À propos</kbd> → <kbd>Ouvrir le dossier des journaux</kbd>) : il montre quand et d'où vient le collage (sans le texte lui-même).

- **Git indique « Another git process seems to be running… index.lock ».** Si aucun git ne tourne en ce moment, supprimez `.git/index.lock` dans le dossier du projet et réessayez.
- **Le canal s'est terminé tout de suite (point rouge).** Lisez le terminal. En général, l'agent n'est pas installé ou pas connecté : relancez-le dans le canal et connectez-vous comme l'agent le demande.
- **« Impossible de démarrer… ».** Le programme de l'agent est absent. Installez-le ou choisissez un autre agent dans ⚙.
- **« Le dossier des projets n'est pas disponible ».** Le disque contenant vos projets n'est pas branché. Branchez-le et appuyez sur ↻ <kbd>Actualiser</kbd>.
- **Les nouveaux fichiers ne s'affichent pas.** La liste s'actualise quand vous revenez à la fenêtre de l'application, ou avec ↻.
- **L'agent s'est fermé aussitôt puis a redémarré.** C'est normal : il n'y avait pas de conversation à reprendre dans ce dossier, l'application a donc lancé l'agent avec une nouvelle.
- **L'agent est absent ou non connecté.** Voir Paramètres → Agents : on y voit l'état de chaque agent et un bouton <kbd>Installer</kbd>.
- **⚠ à côté d'un serveur qui fonctionne.** Le serveur demande un mot de passe ou une clé que l'application ne peut pas saisir. Vérifiez que `git push` fonctionne dans un terminal sans mot de passe (par ex. avec une clé SSH).
- **« L'agent attend » arrive alors que l'agent travaille encore.** L'agent n'a rien affiché pendant un moment (par ex. en attente du réseau). C'est rare ; les notifications peuvent être désactivées dans les paramètres.
- **Les agents se sont arrêtés d'eux-mêmes.** Sans tmux, ils s'arrêtent quand le profil se verrouille ou que l'application se ferme ; après votre connexion, ils redémarrent d'eux-mêmes et reprennent la conversation (sauf si « Restaurer les agents après un redémarrage » est désactivé). Pour garder les agents actifs, installez le paquet `tmux` et vérifiez l'interrupteur dans « Paramètres → Flow ».
- **Impossible de sélectionner du texte à la souris.** Dans tmux, la souris fait défiler et change de volet ; maintenez <kbd>Maj</kbd> pendant la sélection.
- **Pas de bouton de division.** L'agent tourne sans tmux. Activez tmux dans les paramètres et relancez le canal.
- **« Le dossier du canal n'est pas sous git » dans les modifications.** Les modifications ne sont affichées que pour les dossiers sous git.
- **« Le modèle n'est pas lancé » dans un canal avec l'agent personnel.** Appuyez sur <kbd>Démarrer</kbd> dans ce bandeau ou dans « Paramètres → Agent personnel ».
- **L'agent personnel indique « Pas assez de mémoire vidéo ou vive ».** Réduisez la mémoire de la conversation dans « Paramètres → Agent personnel » ou choisissez un modèle plus petit (Q3 au lieu de Q4, par exemple).
- **L'agent personnel répond très lentement.** Le modèle ne tient pas sur la carte graphique et tourne en partie sur le processeur. Réduisez la mémoire de la conversation, fermez les autres programmes qui utilisent la carte graphique ou choisissez un modèle plus petit.
- **La recherche ne trouve rien.** Pour l'instant, seules les conversations avec Claude Code sont parcourues. Vérifiez que le mot est écrit comme dans la conversation.
- **Le minuteur de l'agent tourne alors que je ne travaille pas.** L'agent affiche quelque chose (par ex. une longue compilation) — c'est son travail. Arrêtez l'agent ■ ou désactivez le suivi dans les paramètres.
- **La discussion affiche « La conversation de cet agent n'a pas pu être lue ».** L'agent a changé sa façon de conserver les conversations. Passez à <kbd>Terminal</kbd> : tout y fonctionne.
- **La discussion n'affiche pas une réponse visible dans le terminal.** Certains agents n'écrivent la réponse qu'à la fin d'une étape ; attendez quelques secondes. Si plusieurs canaux avec le même agent travaillent dans un même dossier, la discussion montre la conversation la plus récente ; choisissez celle que vous voulez dans le menu ⋯ → <kbd>Reprendre une session…</kbd>.
- **« Reprendre une session… » affiche une liste vide.** Il n'y a pas encore eu de conversation avec cet agent dans ce dossier, ou l'agent a changé sa façon de conserver les sessions. « Nouvelle session » et « Continuer la dernière » fonctionnent dans tous les cas.
- **Une capture d'écran ne se colle pas.** Cliquez d'abord dans le terminal de l'agent. Si le presse-papiers contient une image mais que rien n'est collé, enregistrez la capture dans un fichier et glissez-le sur la fenêtre.
- **Une vidéo est arrivée sans images.** Il manque au système un codec pour ce format. L'agent a quand même reçu le chemin de la vidéo ; convertissez-la en MP4 ou WebM si vous avez besoin des images.
- **« Ce n'est pas une archive d'export… ».** Choisissez le `.zip` envoyé par le service, sans le décompresser. Pour Gemini, le Takeout doit inclure « Mon activité ».
- **« Impossible de lire les conversations de l'archive… ».** Le service a changé son format d'export. Signalez-le dans les Issues sur GitHub ; en attendant, vous pouvez importer la conversation sous forme de texte : enregistrez-la dans un fichier `.md` et choisissez-le dans <kbd>Importer une conversation…</kbd>.
- **« sans prix » dans les coûts.** Le modèle n'est pas dans le tableau des prix — ajoutez-le dans « Paramètres → Flow → Prix des modèles ».
- **L'ordinateur est éteint ou absent du réseau.** Vérifiez qu'il est allumé et que son profil est ouvert, que les deux appareils sont sur le même réseau ou VPN, et que son pare-feu laisse passer le port (UDP) indiqué dans Paramètres → Accès à Flow.
- **« Oui » et « Non » ne marchent pas.** L'application n'a pas reconnu les options et ne devine pas. Choisissez avec les touches sous la question ou ouvrez le terminal.
