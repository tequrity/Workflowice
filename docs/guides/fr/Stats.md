# Statistiques

## Ce qu'est cette page

Une vue d'ensemble de votre travail sur un jour, une semaine, un mois, 90 jours ou une période personnalisée. La période est comptée à partir du jour sélectionné dans le calendrier à droite. Le sélecteur au-dessus des cartes : <kbd>Mon travail</kbd> — uniquement vos tâches de la discussion et vos événements ; <kbd>Agents</kbd> — le travail des agents IA dans les canaux Flow, séparément.

## Comment choisir une période ou un jour

1. En haut à droite — <kbd>Jour</kbd> · <kbd>Semaine</kbd> · <kbd>Mois</kbd> · <kbd>90 jours</kbd> · <kbd>Personnalisée</kbd>. Une semaine va du lundi au dimanche, un mois est un mois civil.
2. Choisissez n'importe quel jour dans le calendrier à droite — les statistiques affichent le jour, la semaine ou le mois auquel il appartient.
3. Les flèches ‹ › à côté du libellé de la période passent à la période précédente et suivante.
4. <kbd>Personnalisée</kbd> — indiquez les dates dans les champs « du … au … » (`01/11/2026` ou avec le bouton calendrier du champ), ou cliquez sur le jour de début dans le calendrier puis sur le jour de fin avec <kbd>Maj</kbd>. La période est mise en évidence dans le calendrier.

## Comment lire une seule journée

1. Choisissez <kbd>Jour</kbd> et un jour dans le calendrier.
2. « Tâches du jour » est une échelle horaire : une ligne par tâche, les barres montrent quand elle a tourné, la somme est à droite. ✓ — la tâche est terminée. Survolez une barre pour voir son temps.
3. La carte « Première et dernière tâche » montre quand la journée de travail a commencé et fini.
4. L'onglet <kbd>Agents</kbd> affiche la même échelle par canal Flow.

![Une seule journée](../../img/stats-day.png)

## Comment lire le graphique du temps

1. Les barres — le temps de travail par jour : le temps pendant lequel au moins une tâche tournait.
2. La ligne de la seconde couleur d'accent — la médiane sur 7 jours, calculée uniquement sur les jours travaillés (les jours de repos ne la tirent pas vers zéro). Sa dernière valeur se trouve à son extrémité.
3. Survolez un jour (ou atteignez-le avec <kbd>Tab</kbd>) — l'info-bulle affiche le temps de travail, la médiane et le temps total des tâches de ce jour. Le temps des tâches dépasse le temps de travail quand des tâches ont tourné en parallèle : chaque tâche compte en entier.
4. En dessous — « Activité par jour » : entrées de la discussion, tâches commencées et terminées ; survolez un jour pour voir ses chiffres.

## Comment lire les statistiques des agents

1. Appuyez sur <kbd>Agents</kbd> au-dessus des cartes — le choix est mémorisé.
2. Les cartes : le temps total des agents, le nombre de jours où ils ont travaillé, les commits et les dépenses de la période (une estimation selon les prix de <kbd>Paramètres → Flow</kbd>).
3. Le graphique — le temps actif des agents par jour ; survolez un jour pour voir quels canaux ont travaillé.
4. Le tableau — chaque canal : temps, jours, commits, dépenses.

## En cas de problème

- **Le graphique du temps est vide.** Aucun temps n'a été mesuré sur la période — démarrez un minuteur ▶ sous une entrée de la discussion.
- **Un tiret dans la colonne « Dépenses ».** Le canal est fermé (son journal des dépenses a disparu) ou l'agent n'est pas Claude Code.
- **Un « * » à côté du coût ou « ≥ » avant le total.** « * » — plusieurs canaux sont ouverts dans un même dossier et partagent le journal des dépenses de Claude Code (le dossier compte une seule fois dans le total). « ≥ » — tout n'est pas dans le total : certains canaux sont fermés ou un modèle n'a pas de prix dans <kbd>Paramètres → Flow</kbd> ; survolez la carte pour voir quoi.
- **L'échelle du jour est vide.** Aucun temps n'a été mesuré ce jour-là — choisissez un autre jour dans le calendrier ou appuyez sur ‹.
