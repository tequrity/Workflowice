# Statistik

## Was ist diese Seite

Ein Überblick über Ihre Arbeit für einen Tag, eine Woche, einen Monat, 90 Tage oder einen eigenen Zeitraum. Der Zeitraum wird ab dem im Kalender rechts gewählten Tag gezählt. Der Schalter über den Karten: <kbd>Meine Arbeit</kbd> — nur Ihre Aufgaben aus dem Chat und Termine; <kbd>Agenten</kbd> — die Arbeit von KI-Agenten in Flow-Kanälen, separat.

## So wählen Sie einen Zeitraum oder Tag

1. Oben rechts — <kbd>Tag</kbd> · <kbd>Woche</kbd> · <kbd>Monat</kbd> · <kbd>90 Tage</kbd> · <kbd>Eigener</kbd>. Eine Woche geht von Montag bis Sonntag, ein Monat ist ein Kalendermonat.
2. Wählen Sie einen beliebigen Tag im Kalender rechts — die Statistik zeigt den Tag, die Woche oder den Monat, zu dem er gehört.
3. Die Pfeile ‹ › neben der Zeitraumangabe führen zum vorherigen und nächsten Zeitraum.
4. <kbd>Eigener</kbd> — setzen Sie die Daten in den Feldern „von … bis …“ (`01.11.2026` oder mit der Kalenderschaltfläche im Feld), oder klicken Sie im Kalender auf den Starttag und dann mit <kbd>Umschalt</kbd> auf den Endtag. Der Zeitraum wird im Kalender hervorgehoben.

## So lesen Sie einen einzelnen Tag

1. Wählen Sie <kbd>Tag</kbd> und einen Tag im Kalender.
2. „Aufgaben des Tages“ ist eine Stundenskala: eine Zeile pro Aufgabe, Balken zeigen, wann sie lief, die Summe steht rechts. ✓ — die Aufgabe ist beendet. Bewegen Sie die Maus über einen Balken, um seine Zeit zu sehen.
3. Die Karte „Erste und letzte Aufgabe“ zeigt, wann der Arbeitstag begann und endete.
4. Der Tab <kbd>Agenten</kbd> zeigt dieselbe Skala pro Flow-Kanal.

![Ein einzelner Tag](../../img/stats-day.png)

## So lesen Sie das Zeitdiagramm

1. Balken — Arbeitszeit pro Tag: Zeit, in der mindestens eine Aufgabe lief.
2. Die Linie in der zweiten Akzentfarbe — der 7-Tage-Median, nur über die Tage gezählt, an denen Sie gearbeitet haben (freie Tage ziehen ihn nicht auf null). Sein aktueller Wert steht an ihrem Ende.
3. Bewegen Sie die Maus über einen Tag (oder erreichen Sie ihn mit <kbd>Tab</kbd>) — der Tooltip zeigt Arbeitszeit, Median und gesamte Aufgabenzeit für diesen Tag. Die Aufgabenzeit übersteigt die Arbeitszeit, wenn Aufgaben parallel liefen: Jede Aufgabe zählt voll.
4. Darunter — „Aktivität pro Tag“: Chat-Einträge, gestartete und beendete Aufgaben; bewegen Sie die Maus über einen Tag, um seine Zahlen zu sehen.

## So lesen Sie die Agentenstatistik

1. Drücken Sie <kbd>Agenten</kbd> über den Karten — die Auswahl wird gespeichert.
2. Karten: gesamte Agentenzeit, an wie vielen Tagen sie gearbeitet haben, Commits und Kosten für den Zeitraum (eine Schätzung nach den Preisen unter <kbd>Einstellungen → Flow</kbd>).
3. Das Diagramm — aktive Zeit der Agenten pro Tag; bewegen Sie die Maus über einen Tag, um zu sehen, welche Kanäle gearbeitet haben.
4. Die Tabelle — jeder Kanal: Zeit, Tage, Commits, Kosten.

## Wenn etwas schiefgelaufen ist

- **Das Zeitdiagramm ist leer.** Im Zeitraum wurde keine Zeit erfasst — starten Sie einen Timer ▶ unter einem Chat-Eintrag.
- **Ein Strich in der Spalte „Kosten“.** Der Kanal ist geschlossen (sein Kostenprotokoll ist weg) oder der Agent ist nicht Claude Code.
- **Ein „*“ neben den Kosten oder „≥“ vor der Summe.** „*“ — mehrere Kanäle sind in einem Ordner geöffnet und teilen sich das Kostenprotokoll von Claude Code (der Ordner zählt in der Summe nur einmal). „≥“ — nicht alles ist in der Summe: Einige Kanäle sind geschlossen oder ein Modell hat keinen Preis unter <kbd>Einstellungen → Flow</kbd>; bewegen Sie die Maus über die Karte, um zu sehen, was.
- **Die Tagesskala ist leer.** An diesem Tag wurde keine Zeit erfasst — wählen Sie einen anderen Tag im Kalender oder drücken Sie ‹.
