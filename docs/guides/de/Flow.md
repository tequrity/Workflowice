# Flow

## Was ist diese Seite

Hier arbeiten KI-Agenten: Claude Code, OpenCode, Gemini CLI, Codex oder ein beliebiger eigener Befehl. Jeder **Kanal** ist ein Agent in einem echten Terminal, der in einem Projektordner läuft. Links ist die Karte „Kanäle“, in der Mitte das Terminal des gewählten Kanals mit Name und Ordner darüber. Rechts sind die Kennzahlen des Agenten („Tokens“, „Woche“, „Steuerung“) und darunter Ihr Ordner „Projekte“ mit eigenem Scrollbereich.

## Was Sie hier tun können

- mit dem Agenten in einem Chatfenster im Stil der App sprechen oder zu seinem Terminal wechseln (<kbd>Chat</kbd> / <kbd>Terminal</kbd> über dem Agenten);
- einen Agenten mit ▶ in einem Projektordner starten und mit ■ stoppen;
- mehrere Kanäle laufen lassen und mit <kbd>Strg+1</kbd>…<kbd>Strg+9</kbd> wechseln;
- einen Kanal mit seinem Kreuz, per Mittelklick oder über das Kontextmenü schließen; einen Kanal umbenennen;
- normale Terminals öffnen (das Terminal-Symbol in der Karte „Kanäle“ oder Mittelklick auf eine freie Stelle in der Kanalliste);
- rechts sehen, wie viele Tokens der Agent heute, in 7 oder 30 Tagen verbraucht hat, wie viel seiner Eingabe aus dem Cache kam (der Ring) und wie die Arbeit Tag für Tag lief;
- sehen, wo ein Agent etwas geschrieben hat, während Sie woanders waren (blauer Punkt), und wo er **auf Sie wartet** (gelber Punkt + Benachrichtigung);
- den git-Zustand jedes Projekts sehen: nicht committete Dateien und, für jeden Server getrennt (GitHub, Forgejo…), ob alles gepusht ist;
- im Projektordner Ordner und `.md`-Notizen anlegen, umbenennen oder in den Papierkorb verschieben;
- mit dem Agenten eine neue Sitzung beginnen, eine beliebige frühere fortsetzen oder eine lange Unterhaltung verdichten — im Kanalmenü ⋯;
- einen Screenshot, ein Video oder eine beliebige Datei in die Unterhaltung einfügen — <kbd>Strg+V</kbd> oder ins Fenster des Agenten ziehen;
- eine Unterhaltung von einem Agenten zu einem anderen mitnehmen, auch aus ChatGPT, Claude.ai oder Gemini;
- `.md`-Dateien (einen Plan, `README.md`, `PLAN.md`) direkt hier im Editor öffnen.

## So beginnen Sie die Arbeit an einem Projekt

1. Drücken Sie rechts <kbd>Projektordner wählen</kbd> und wählen Sie den Ordner mit Ihren Projekten (einmalig; ändern unter Einstellungen → Flow).
2. Drücken Sie ▶ <kbd>Starten</kbd> neben einem Projekt. Ein Kanal mit dem Namen des Ordners erscheint, und der Agent startet darin.
3. Sprechen Sie wie gewohnt im Terminal mit dem Agenten. Haben Sie in diesem Ordner schon mit Claude gesprochen, wird die Unterhaltung fortgesetzt.
4. Um den Agenten zu stoppen, drücken Sie ■ <kbd>Stoppen</kbd> neben dem Projekt oder oben im Kanal. Alles, was der Agent gestartet hat (Entwicklungsserver, Hintergrundbefehle), endet mit ihm — unter Linux und unter Windows. Der Bildschirminhalt bleibt, bis Sie den Kanal erneut starten.

## So schließen Sie einen Kanal

1. Bewegen Sie die Maus über einen Kanal in der Liste links — anstelle seiner Nummer erscheint ein Kreuz.
2. Klicken Sie auf das Kreuz. Oder Mittelklick auf den Kanal, oder Rechtsklick → <kbd>Schließen</kbd>.
3. Läuft im Kanal etwas, fragt die App zuerst nach — drücken Sie <kbd>Stoppen und schließen</kbd>. Der Agent oder das Terminal stoppt, und der Kanal verschwindet aus der Liste.

Die Unterhaltung mit dem Agenten geht nicht verloren: ▶ neben dem Projekt rechts öffnet einen neuen Kanal, und Claude setzt dieselbe Unterhaltung fort.

Per Rechtsklick auf einen Kanal können Sie ihn außerdem <kbd>Umbenennen</kbd>, <kbd>Stoppen</kbd> oder <kbd>Starten</kbd> und die <kbd>Kanaleinstellungen</kbd> öffnen.

![Kanalmenü](../../img/flow-channel-menu.png)

## So öffnen Sie ein normales Terminal

1. Drücken Sie in der Karte „Kanäle“ das Terminal-Symbol neben <kbd>+</kbd>. Oder Mittelklick auf eine freie Stelle in der Kanalliste.
2. „Terminal 1“ (dann 2, 3…) erscheint in der Liste, bereits in Ihrem Benutzerordner geöffnet.
3. Es ist Ihre gewohnte Shell mit Ihren Einstellungen: zsh liest `~/.zshrc`, bash seine eigenen Dateien, genau wie im System-Terminal.
4. Umbenennen per Rechtsklick → <kbd>Umbenennen</kbd>. Schließen wie jeden Kanal (Kreuz, Mittelklick, Menü).

Das Terminal läuft wie die Agenten in tmux: Das Schließen der App stoppt es nicht. Zeit in einem Terminal zählt nicht als Agentenarbeit.

![Terminal in Flow](../../img/flow-terminal.png)

## So erstellen Sie selbst einen Kanal

1. Drücken Sie in der Karte „Kanäle“ <kbd>+</kbd> (<kbd>Neuer Kanal</kbd>).
2. Geben Sie einen Namen ein, drücken Sie <kbd>Ordner wählen</kbd> und wählen Sie einen Agenten.
3. Bei <kbd>Eigener Befehl</kbd> geben Sie einen Befehl ein (zum Beispiel `npm run dev`) oder lassen das Feld für ein einfaches Terminal leer.
4. Drücken Sie <kbd>Speichern</kbd>, dann <kbd>Starten</kbd>.

Einen Kanal ändern Sie mit ⚙ oben im Kanal oder per Doppelklick in der Liste. Ziehen Sie Kanäle, um sie neu anzuordnen: Eine blaue Linie zeigt, wo der Kanal landet.

## So arbeiten Sie mit Projektdateien

1. Klicken Sie rechts auf einen Ordner, um ihn auszuklappen.
2. Rechtsklick oder <kbd>⋯</kbd>: <kbd>Neuer Ordner</kbd>, <kbd>Neue .md-Notiz</kbd>, <kbd>Umbenennen</kbd>, <kbd>In den Papierkorb</kbd>.
3. Klicken Sie auf eine `.md`-Datei, um sie in der Mitte zu öffnen; sie speichert sich selbst. Zurück mit <kbd>Zurück zum Terminal</kbd>.

## So sehen Sie, was gepusht ist

Die git-Markierungen stehen unter dem Kanalnamen und im Terminal-Kopf. Bewegen Sie die Maus darüber, um Details zu sehen.

- <kbd>✎3</kbd> — 3 Dateien geändert oder hinzugefügt und nicht committet;
- <kbd>origin ✓</kbd> — der Server `origin` hat alles;
- <kbd>forgejo ↑2</kbd> — 2 Commits noch nicht nach `forgejo` gepusht; „Tag“ — ein Tag (z. B. eine neue Version) ist nicht gepusht;
- <kbd>origin ↓</kbd> — der Server hat neuere Commits als Sie;
- <kbd>forgejo ⚠</kbd> (gestrichelt) — der Server hat nicht innerhalb von 10 Sekunden geantwortet (aus oder kein Netz).

Das Projekt rechts hat eine einzige Markierung: die wichtigste davon. Server werden alle 5 Minuten geprüft, wenn Sie zum Fenster zurückkehren, nachdem ein Agent beendet wurde und mit der Schaltfläche ↻ neben den Markierungen. Die App liest nur den Zustand der Server und ändert nie Ihre Repositorys.

## So sprechen Sie im Chat mit dem Agenten

Kanäle mit Claude Code, Codex, Gemini CLI und OpenCode öffnen sich als Chat: Ihre Nachrichten rechts, die Antworten des Agenten als Text und was er getan hat (gelesen, geändert, ausgeführt) als kurze Zeilen. Klicken Sie auf eine Zeile, um die Änderung in der Datei oder die Ausgabe des Befehls zu sehen.

1. Schreiben Sie unten eine Nachricht und drücken Sie <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> für eine neue Zeile).
2. Eine Datei: die Büroklammer, <kbd>Strg+V</kbd> oder einfach in den Chat ziehen.
3. Während der Agent arbeitet, steht über dem Eingabefeld, was er gerade tut; <kbd>Antwort anhalten</kbd> unterbricht ihn.
4. Bittet der Agent um Erlaubnis oder bietet er eine Auswahl an, erscheint die Karte <kbd>Der Agent wartet auf Sie</kbd> mit seinem Bildschirm und Tasten-Schaltflächen (1, 2, 3, Pfeile, <kbd>Enter</kbd>, <kbd>Esc</kbd>). Für alles Weitere: <kbd>Terminal öffnen</kbd>.
5. Der Umschalter <kbd>Chat</kbd> / <kbd>Terminal</kbd> über dem Agenten zeigt denselben Agenten und dieselbe Unterhaltung; die App merkt sich die Wahl für jeden Kanal.

![Chat mit einem Agenten](../../img/flow-chat.png)

Der Agent arbeitet genauso wie im Terminal, mit Ihrer Anmeldung und seinen eigenen Einstellungen: Der Chat liest die Aufzeichnung der Unterhaltung, die der Agent selbst führt, und tippt Ihre Nachrichten in sein Terminal.

![Der Agent wartet auf Sie](../../img/flow-chat-waiting.png)

## Wenn ein Agent auf Sie wartet

Ist ein Agent fertig oder bittet um Erlaubnis, während Sie in einem anderen Kanal, auf einer anderen Seite oder in einem anderen Fenster sind, wird der Punkt des Kanals gelb, ein Ton erklingt, eine Systembenachrichtigung erscheint und die App blinkt in der Taskleiste. Die Markierung verschwindet, sobald Sie den Kanal öffnen.

- Benachrichtigungen schalten Sie unter Einstellungen → Flow aus; den Ton wählen Sie unter Einstellungen → Benachrichtigungen (<kbd>Stumm</kbd> schaltet ihn aus).
- Die App betrachtet einen Agenten als wartend, wenn er die Terminalglocke auslöst oder gearbeitet hat und dann 10 Sekunden still war.

Die Zahl der auf Sie wartenden Agenten ist auch von anderen Seiten aus sichtbar: eine gelbe Zahl neben <kbd>Flow</kbd> im linken Menü. Ein roter Punkt dort bedeutet, dass ein Agent mit Fehler beendet wurde und Sie den Kanal noch nicht geöffnet haben.

Agenten laufen in tmux (falls installiert): Schließen Sie das Fenster oder sperren Sie das Profil, und der Agent arbeitet weiter; wenn Sie die App wieder öffnen, verbindet sich der Kanal mit derselben Sitzung. Auch ein Neuladen des Fensters (<kbd>F5</kbd>) unterbricht Agenten nicht.

Nach dem Herunterfahren des Computers (oder einem Stromausfall) oder ohne tmux nach dem Schließen der App starten Kanäle, die liefen, von selbst neu, sobald Sie sich anmelden, und setzen ihre Unterhaltung fort. Kanäle, die Sie mit <kbd>Stoppen</kbd> gestoppt haben oder deren Agent sich selbst beendet hat (z. B. `/exit`), werden nicht wiederhergestellt. Ausschalten unter „Einstellungen → Flow → Agenten nach einem Neustart wiederherstellen“.

## So arbeiten Sie mit den Agenten eines anderen Computers

Flow auf dem Telefon oder einem anderen PC zeigt die Kanäle Ihres Computers: dieselben Agenten und dieselben Unterhaltungen, keine Kopie. Die Agenten selbst laufen auf jenem Computer.

1. Am PC mit den Agenten: Einstellungen → **Zugriff auf Flow** → Zugriff einschalten → <kbd>Gerät verbinden</kbd>.
2. Am Telefon oder am anderen PC: <kbd>Flow</kbd> → <kbd>Computer hinzufügen</kbd>. Mit dem Telefon scannen Sie den Code, am PC geben Sie Adresse und Code ein.
3. Vergleichen Sie die vier Wörter auf beiden Bildschirmen. Sind sie gleich, wählen Sie am PC die Zugriffsstufe und drücken <kbd>Wörter stimmen, erlauben</kbd>. Sind sie verschieden, brechen Sie ab.
4. Bestätigen Sie am Telefon mit Fingerabdruck oder Bildschirmsperre, dass Sie es sind. Das Telefon fragt nach 15 Minuten ohne Aktivität und mindestens alle 8 Stunden erneut.
5. Wählen Sie einen Kanal. Am Telefon stehen die wartenden zuerst; <kbd>Ja</kbd>, <kbd>Nein</kbd>, <kbd>Esc</kbd> und <kbd>Ctrl+C</kbd> sind über dem Feld, Terminal und Dateien oben. Am PC stehen die Kanäle anderer Computer unter Ihren eigenen, und ein pflaumenfarbener Rahmen erinnert daran, wohin Ihre Worte gehen.

![Ein Kanal eines anderen Computers am PC](../../img/flow-remote.png)

![Flow auf dem Telefon](../../img/phone-flow.png)

Gut zu wissen:

- Beide Geräte müssen im selben Netzwerk oder in Ihrem VPN sein. Über das Internet ohne VPN gibt es keinen Zugriff.
- Nach einem Neustart jenes PCs muss dort jemand das Profil öffnen.
- Solange der Agent etwas fragt, ist das Nachrichtenfeld gesperrt, damit eine Nachricht nicht versehentlich zur Antwort wird.
- Lässt der Agent mehrere Optionen zu, setzen die Nummern nur Häkchen. Ist alles markiert, drücken Sie <kbd>Auswahl senden</kbd>.
- Angehängte Dateien werden an jenen Computer gesendet.
- Meldungen, dass ein Agent wartet, kommen nur, solange die App geöffnet ist.
- Mit der Stufe „Nur ansehen“ können Sie zusehen, aber nicht schreiben.

## So legen Sie fest, ob Claude Code um Erlaubnis fragt

Normalerweise fragt Claude Code im Terminal, bevor es einen Befehl ausführt oder eine Datei ändert (wann genau, bestimmen seine eigenen Einstellungen). In einem neuen Profil lässt die App das so. Damit es ohne Rückfragen arbeitet:

1. Öffnen Sie <kbd>Einstellungen</kbd> → <kbd>Agenten</kbd> und schalten Sie auf der Karte Claude Code <kbd>Claude Code ohne Rückfragen arbeiten lassen</kbd> ein.
2. Stoppen Sie den Kanal und starten Sie ihn erneut.

**Vorsicht:** Claude Code wird dann mit `--dangerously-skip-permissions` gestartet. Es führt beliebige Befehle aus und ändert oder löscht alle Dateien, auf die Ihr Konto Zugriff hat, ohne vorher zu fragen. Auch Text, den es in einem Projekt oder auf einer Webseite liest, kann sein Verhalten beeinflussen.

Die anderen Agenten werden ohne solche Optionen gestartet und richten sich nach ihren eigenen Einstellungen.

## So arbeiten Sie mit Ihrem eigenen Agenten

Der eigene Agent arbeitet mit einem Modell auf Ihrem Computer oder Server (wie Sie ihn starten: [Einstellungen](Settings.md#so-starten-sie-ihren-eigenen-agenten-mit-ihrem-eigenen-modell)). Statt eines Terminals zeigt der Kanal eine Unterhaltung, die die App selbst darstellt.

![Eigener Agent in Flow](../../img/flow-local.png)

1. Erstellen Sie einen Kanal (oder öffnen Sie ⚙ eines vorhandenen) und wählen Sie den Agenten <kbd>Eigener Agent</kbd>.
2. Schreiben Sie die Aufgabe und drücken Sie <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> beginnt eine neue Zeile).
3. Der Agent listet, liest und durchsucht die Dateien des Kanalordners selbstständig; jede Aktion erscheint unter der Antwort – klicken Sie darauf, um das Ergebnis zu sehen.
4. Bevor der Agent eine Datei ändert, zeigt er die Änderungen (rot: was er entfernt, grün: was er hinzufügt), und bevor er einen Befehl ausführt, den Befehl. Drücken Sie <kbd>Erlauben</kbd> oder <kbd>Ablehnen</kbd>, oder erlauben Sie solche Aktionen für den Rest der Unterhaltung.
5. <kbd>Stoppen</kbd> unterbricht die aktuelle Antwort. <kbd>Neues Gespräch</kbd> beginnt von vorn, frühere Gespräche bleiben in der Liste über dem Gespräch: Wählen Sie eines, um dorthin zurückzukehren. Der Papierkorb daneben löscht das geöffnete Gespräch.

Der Agent bleibt im Kanalordner. Unten sehen Sie, wie viel vom Gesprächsgedächtnis belegt ist und wie schnell das Modell schreibt. Wenn das Gedächtnis voll ist, werden die ältesten Teile der Unterhaltung von selbst gekürzt. Unterhaltungen werden verschlüsselt im Profil gespeichert.

Gespräche gehören zum Projekt, nicht zum Kanal: Sie erscheinen in jedem Kanal mit demselben Ordner und bei eingeschalteter Gesprächssynchronisierung auch im Kanal dieses Projekts auf Ihrem anderen Computer ([so schalten Sie sie ein](Settings.md#so-synchronisieren-sie-gespräche-des-eigenen-agenten-zwischen-ihren-computern)). Das Projekt wird am git-Repository (seiner `origin`-Adresse) erkannt, ohne git am Ordnernamen. Heißt der Ordner auf dem anderen Computer anders, tragen Sie auf beiden im ⚙ des Kanals dasselbe <kbd>Projekt für Gespräche</kbd> ein. Ein Gespräch, das auf zwei Computern weitergeführt wurde, während sie einander nicht sehen konnten, wird zu zwei: Das zweite ist als „Zweig von einem anderen Computer“ markiert.

## So fügen Sie einen fertigen Befehl ein

1. Klicken Sie im Kanalkopf auf <kbd>Befehle</kbd>.
2. Wählen Sie einen Befehl — der Text geht ins Terminal des Agenten (und wird sofort gesendet, wenn so eingestellt).
3. Eigene Befehle — <kbd>Befehle bearbeiten…</kbd> im selben Menü (öffnet „Einstellungen → Flow“).

## So beginnen Sie eine neue Sitzung oder setzen eine frühere fort

Lange Unterhaltungen ermüden Agenten: Sie kommen öfter durcheinander und erfinden Dinge. Dann ist es besser, eine neue Sitzung zu beginnen — die alte geht dabei nicht verloren.

1. Klicken Sie auf ⋯ neben dem Kanalnamen (oder Rechtsklick auf den Kanal).
2. Wählen Sie <kbd>Neue Sitzung</kbd> — der Agent startet mit einer leeren Unterhaltung neu. Arbeitet er gerade, fragt die App zuerst nach.
3. Um zu einer früheren zurückzukehren — <kbd>Sitzung fortsetzen…</kbd>: Die Liste zeigt bei jeder den Titel (die ersten Worte der Unterhaltung), wann sie war und wie groß sie ist. Klicken Sie auf die gewünschte.
4. Sie wollen die Unterhaltung nicht verlieren, aber der Agent schweift schon ab — <kbd>Gespräch verdichten</kbd>: Der Agent fasst sich selbst kurz zusammen, was bisher war.

Wird eine Unterhaltung lang, erscheint über dem Terminal eine unauffällige Leiste mit denselben Schaltflächen; mit ✕ blenden Sie sie aus.

![Sitzung auswählen](../../img/flow-session-menu.png)

Im selben Menü gibt es <kbd>Sitzungs-ID kopieren</kbd> (um diese Unterhaltung in einem normalen Terminal zu öffnen), <kbd>Projektordner öffnen</kbd> und <kbd>Kanal duplizieren</kbd> — ein zweiter Agent im selben Ordner.

## So fügen Sie einen Screenshot, ein Video oder eine beliebige Datei ein

1. Kopieren Sie einen Screenshot (oder eine Datei im Dateimanager).
2. Klicken Sie in das Terminal des Agenten und drücken Sie <kbd>Strg+V</kbd> — oder ziehen Sie die Datei einfach ins Fenster des Agenten.
3. In der Eingabezeile des Agenten erscheint der Pfad zur Datei — schreiben Sie dazu, was damit geschehen soll, und senden Sie ab.

Jede Datei geht: HTML, CSS, eine Tabelle, ein PDF, ein Archiv. Der Agent liest sie selbst. Aus einem Video nimmt die App zusätzlich 8 Einzelbilder — Agenten können Bilder ansehen, aber keine Videos. Eingefügte Dateien liegen im eigenen Ordner der App und werden nach 7 Tagen von selbst gelöscht.

## So nehmen Sie eine Unterhaltung zu einem anderen Agenten mit

1. Wählen Sie im Kanalmenü ⋯ <kbd>Gespräch exportieren…</kbd>, klicken Sie auf die Unterhaltung und wählen Sie einen Ordner. Dort erscheint ein Ordner mit der Unterhaltung: `conversation.md` (die ganze Unterhaltung als Text), `media/` (Bilder, Ton, Video) und `original/` (die Datei des Agenten selbst).
2. Im Kanal eines anderen Agenten — <kbd>Gespräch importieren…</kbd> und `conversation.md` aus diesem Ordner wählen. Der Agent bekommt die Unterhaltung und macht dort weiter.
3. Importieren Sie in denselben Agenten (zum Beispiel auf einem anderen Computer), wird die Unterhaltung genau so wiederhergestellt, wie sie war.

**Aus ChatGPT, Claude.ai oder Gemini.** Laden Sie zuerst Ihre Daten im Dienst selbst herunter:

- ChatGPT — „Einstellungen → Datenkontrollen → Daten exportieren“, das Archiv kommt per E-Mail;
- Claude.ai — „Einstellungen → Datenschutz → Daten exportieren“;
- Gemini — [Google Takeout](https://takeout.google.com), nur „Meine Aktivitäten“ → „Gemini-Apps“ (JSON ist zuverlässiger als HTML).

Dann im Kanal — <kbd>Gespräch importieren…</kbd>, die heruntergeladene `.zip` wählen und in der Liste auf die Unterhaltung klicken.

Was mitkommt: ChatGPT — Text, Bilder und Ton; Claude.ai — Text und der Inhalt angehängter Dokumente (sein Archiv enthält keine Bilder, nur deren Namen); Gemini — Anfragen, Antworten und angehängte Dateien. Gemini speichert einzelne Anfragen statt Unterhaltungen: Die App fügt sie über den Link zur Unterhaltung zusammen und, wo keiner da ist, nach der Zeit (eine Pause von mehr als 30 Minuten beginnt eine neue Unterhaltung).

> Ein Export besteht aus normalen Dateien ohne Verschlüsselung. Prüfen Sie vor dem Weitergeben, dass keine Passwörter oder Schlüssel darin stehen.

## So öffnen Sie ein Terminal neben dem Agenten

1. Der Agent muss in tmux laufen. Klicken Sie im Kanalkopf auf die Schaltfläche zum Teilen.
2. Wählen Sie <kbd>Terminal rechts</kbd> oder <kbd>Terminal unten</kbd> — im Projektordner öffnet sich eine Shell.
3. Wechseln Sie mit der Maus zwischen den Teilen. Schließen mit `exit`; der Agent arbeitet weiter.

## So sehen Sie, was der Agent geändert hat

1. Klicken Sie im Kanalkopf auf <kbd>Änderungen</kbd>.
2. Oben — der Commit, ab dem die Änderungen gezählt werden, und wie viele Commits der Agent gemacht hat; darunter — die Dateien (`+` hinzugefügte Zeilen, `−` entfernte, „neu“ — noch nicht in git).
3. Klicken Sie auf eine Datei, um ihre Änderungen aus- oder einzuklappen. Schließen mit ✕.

![Änderungen dieser Sitzung](../../img/flow-diff.png)

Ausgangspunkt ist der Zustand des Ordners beim letzten Start des Agenten. Es ist nur eine Ansicht: Nichts wird rückgängig gemacht.

## Was ein Agent kostet

Auf einen Blick — rechts, ohne Klicks: Die Karte „Tokens“ zeigt neue Tokens (was der Agent zum ersten Mal gelesen und geschrieben hat), die Ausgabe, wie viel erneut aus dem Cache gelesen wurde und den Betrag für den in „Steuerung“ gewählten Zeitraum (<kbd>Heute</kbd>, <kbd>7 Tage</kbd>, <kbd>30 Tage</kbd>), und der Ring zeigt, wie viel der Eingabe der Agent aus dem Cache gelesen hat (je mehr, desto günstiger). Erneut aus dem Cache gelesen wird die ganze Unterhaltung, die der Agent vor jeder Antwort noch einmal liest: Das erreicht leicht zig Millionen am Tag, kostet aber zehnmal weniger und wird daher nicht zu den Tokens gezählt. „Woche“ zeigt neue Tokens für jeden der letzten 7 Tage, der Balken von heute ist der letzte. Die Zahlen werden alle zwei Minuten aktualisiert.

Im Detail:

1. Klicken Sie in der Karte „Steuerung“ rechts auf <kbd>Kosten</kbd>.
2. Wählen Sie einen Zeitraum: <kbd>Heute</kbd>, <kbd>7 Tage</kbd> oder <kbd>30 Tage</kbd>.
3. Sie sehen die Summe, Tokens pro Tag und pro Modell. Modellpreise ändern Sie unter „Einstellungen → Flow → Modellpreise“.

![Agentenkosten](../../img/flow-costs.png)

Vorerst werden Kosten nur für Claude Code berechnet. Mit einem Pro/Max-Abonnement werden Tokens nicht abgerechnet — es ist eine Schätzung zu API-Preisen.

## So finden Sie etwas in Unterhaltungen mit Agenten

1. Klicken Sie in der oberen Karte auf das Feld <kbd>Unterhaltungen durchsuchen</kbd> oder drücken Sie <kbd>Strg+Umschalt+F</kbd> (funktioniert auch im Terminal).
2. Geben Sie ein Wort oder eine Phrase ein — ab 2 Zeichen. Groß- und Kleinschreibung spielt keine Rolle.
3. Die Liste zeigt, wer es gesagt hat (<kbd>Sie</kbd> oder <kbd>Agent</kbd>), das Projekt und die Uhrzeit. Wählen Sie eine Zeile mit ↑↓ und drücken Sie <kbd>Enter</kbd> (oder klicken Sie).
4. Die Unterhaltung öffnet sich in der Mitte an der gefundenen Stelle, Treffer sind hervorgehoben. Schließen mit ✕.

![Unterhaltungen durchsuchen](../../img/flow-search.png)

Durchsucht werden alle Unterhaltungen mit Claude Code auf diesem Computer, auch wenn Unterhaltungsprotokolle aus sind. Die erste Suche kann eine Sekunde dauern.

## So wird die Arbeitszeit des Agenten gezählt

Während ein Agent arbeitet oder Sie ihm schreiben, zeigt der Chat einen laufenden Timer der Aufgabe „Kanal · Agent“. Schweigen Agent und Sie beide länger als 5 Minuten, stoppt der Timer bei der letzten Aktion und startet wieder, wenn die Arbeit weitergeht. Eine Aufgabe pro Kanal und Tag.

- Diese Zeit steht nicht im Bericht, denn er handelt von Ihrer eigenen Arbeit. Zeit, Commits und Kosten jedes Kanals finden Sie unter <kbd>Statistik</kbd> → <kbd>Agenten</kbd>.
- Wollen Sie diesen Kanal heute nicht zählen — klicken Sie im Chat bei seiner Aufgabe auf „Beenden“.
- Ganz ausschalten — „Einstellungen → Flow → Arbeitszeit der Agenten erfassen“.

## So kopieren Sie eine lange Antwort des Agenten

Die Auswahl im Terminal selbst reicht nicht über den sichtbaren Bildschirm hinaus, deshalb wurde lange Ausgabe nur teilweise kopiert. So nehmen Sie alles:

1. Klicken Sie auf <kbd>Kanaltext</kbd> (das Kopiersymbol über dem Terminal).
2. Ein Fenster mit dem ganzen Kanalverlauf als einfachem Text öffnet sich, nach unten gescrollt — zum Neuesten.
3. Markieren Sie das Gewünschte mit der Maus (Scrollen beim Markieren geht) — es wird sofort kopiert; oder klicken Sie auf <kbd>Alles kopieren</kbd>.
4. <kbd>Esc</kbd> oder <kbd>Schließen</kbd> — zurück zum Terminal.

Lange Zeilen sind in diesem Text nicht durch den Bildschirmumbruch zerteilt, und Tabellen des Agenten werden nach dem Einfügen in den Chat zu echten Tabellen.

## Tasten im Terminal

- <kbd>Strg+C</kbd> funktioniert wie in jedem Terminal: Es unterbricht den Agenten;
- <kbd>Strg+Umschalt+C</kbd> kopiert die Auswahl, <kbd>Strg+V</kbd> oder <kbd>Strg+Umschalt+V</kbd> fügt ein;
- die mittlere Maustaste fügt ein, was Sie zuletzt markiert haben (hier oder in einer anderen App) — einmal; die rechte Taste fügt im Terminal nichts ein;
- <kbd>Strg+1</kbd>…<kbd>Strg+9</kbd> wechseln Kanäle, <kbd>F1</kbd> öffnet diese Hilfe.
- Ausgabe scrollen: Mausrad oder <kbd>Bild↑</kbd> / <kbd>Umschalt+Bild↑</kbd>; <kbd>Bild↓</kbd> oder <kbd>q</kbd> bringt Sie zurück nach unten. In Claude Code und anderen Vollbildprogrammen, die die Maus selbst verarbeiten, scrollt das Programm.
- Beginnen Sie zu tippen, während der Verlauf nach oben gescrollt ist — das Terminal springt nach unten, und der Text geht an das Programm.
- <kbd>Befehle</kbd>, <kbd>Änderungen</kbd> und <kbd>Kosten</kbd> gibt es nur in Agentenkanälen, nicht in einem einfachen Terminal.

## Wenn etwas schiefgelaufen ist

- **Claude Code ist im hellen Design dunkel** (Ihre Nachrichten erscheinen als dunkelgrauer Balken). Die App startet Claude Code mit demselben Design wie ihr eigenes — hell oder dunkel — und behält Ihre Variante bei (zum Beispiel farbenblindfreundlich). Der Agent übernimmt das Design beim Start; wurde er mit einem anderen Design gestartet (vor einem Update oder Designwechsel), erscheint über dem Terminal ein Balken mit <kbd>Neu starten</kbd> — drücken Sie ihn; die Unterhaltung wird fortgesetzt.

- **In einer Unterhaltung mit dem Agenten tauchten Wörter auf, die Sie nicht gesendet haben** (zum Beispiel Schaltflächennamen von einer anderen Seite). Eingefügter Text erreicht den Agenten nur direkt nach einer Aktion im Terminal — Mittelklick, <kbd>Strg+V</kbd>, <kbd>Strg+Umschalt+V</kbd> oder <kbd>Umschalt+Einfg</kbd>. Tauchen solche Wörter dennoch auf, beschreiben Sie, was Sie unmittelbar davor getan haben, und senden Sie das Protokoll (<kbd>Einstellungen</kbd> → <kbd>Info</kbd> → <kbd>Protokollordner öffnen</kbd>): Es zeigt, wann und woher das Einfügen kam (ohne den Text selbst).

- **Git meldet „Another git process seems to be running… index.lock“.** Läuft gerade kein git, löschen Sie `.git/index.lock` im Projektordner und versuchen Sie es erneut.
- **Der Kanal endete sofort (roter Punkt).** Lesen Sie das Terminal. Meist ist der Agent nicht installiert oder nicht angemeldet: Starten Sie ihn erneut im Kanal und melden Sie sich an, wie der Agent es verlangt.
- **„Could not start…“.** Das Agentenprogramm fehlt. Installieren Sie es oder wählen Sie unter ⚙ einen anderen Agenten.
- **„Der Projektordner ist nicht verfügbar“.** Das Laufwerk mit Ihren Projekten ist nicht angeschlossen. Schließen Sie es an und drücken Sie ↻ <kbd>Aktualisieren</kbd>.
- **Neue Dateien werden nicht angezeigt.** Die Liste aktualisiert sich, wenn Sie zum App-Fenster zurückkehren, oder mit ↻.
- **Der Agent schloss sich sofort und startete dann erneut.** Das ist so gewollt: In diesem Ordner gab es keine Unterhaltung zum Fortsetzen, also hat die App den Agenten mit einer neuen gestartet.
- **Der Agent fehlt oder ist nicht angemeldet.** Siehe Einstellungen → Agenten: Dort stehen der Zustand jedes Agenten und eine Schaltfläche <kbd>Installieren</kbd>.
- **⚠ neben einem Server, der funktioniert.** Der Server verlangt ein Passwort oder einen Schlüssel, den die App nicht eingeben kann. Prüfen Sie, ob `git push` in einem Terminal ohne Passwort funktioniert (z. B. mit einem SSH-Schlüssel).
- **„Agent wartet“ kommt, obwohl der Agent noch arbeitet.** Der Agent hat eine Weile nichts ausgegeben (z. B. Warten auf das Netz). Das ist selten; Benachrichtigungen lassen sich in den Einstellungen ausschalten.
- **Agenten haben sich selbst gestoppt.** Ohne tmux stoppen sie, wenn das Profil gesperrt oder die App geschlossen wird; nach Ihrer Anmeldung starten sie von selbst neu und setzen die Unterhaltung fort (sofern „Agenten nach einem Neustart wiederherstellen“ nicht aus ist). Damit Agenten weiterlaufen, installieren Sie das Paket `tmux` und prüfen den Schalter unter „Einstellungen → Flow“.
- **Text lässt sich mit der Maus nicht markieren.** In tmux scrollt die Maus und wechselt Bereiche; halten Sie beim Markieren <kbd>Umschalt</kbd> gedrückt.
- **Keine Schaltfläche zum Teilen.** Der Agent läuft ohne tmux. Schalten Sie tmux in den Einstellungen ein und starten Sie den Kanal neu.
- **„Der Kanalordner ist nicht in git“ bei den Änderungen.** Änderungen werden nur für Ordner mit git angezeigt.
- **„Das Modell läuft nicht“ in einem Kanal mit eigenem Agenten.** Drücken Sie <kbd>Starten</kbd> in diesem Streifen oder in „Einstellungen → Eigener Agent“.
- **Der eigene Agent meldet „Nicht genug Grafik- oder Arbeitsspeicher“.** Verkleinern Sie das Gesprächsgedächtnis in „Einstellungen → Eigener Agent“ oder wählen Sie ein kleineres Modell (z. B. Q3 statt Q4).
- **Der eigene Agent antwortet sehr langsam.** Das Modell passt nicht auf die Grafikkarte und läuft teilweise auf dem Prozessor. Verkleinern Sie das Gesprächsgedächtnis, schließen Sie andere Programme, die die Grafikkarte nutzen, oder wählen Sie ein kleineres Modell.
- **Die Suche findet nichts.** Vorerst werden nur Unterhaltungen mit Claude Code durchsucht. Prüfen Sie, ob das Wort so geschrieben ist wie in der Unterhaltung.
- **Der Timer des Agenten läuft, obwohl ich nicht arbeite.** Der Agent gibt etwas aus (z. B. einen langen Build) — das ist seine Arbeit. Stoppen Sie den Agenten ■ oder schalten Sie die Erfassung in den Einstellungen aus.
- **Der Chat zeigt „Das Gespräch dieses Agenten ließ sich nicht lesen“.** Der Agent speichert seine Unterhaltungen inzwischen anders. Wechseln Sie zu <kbd>Terminal</kbd>: Dort funktioniert alles.
- **Der Chat zeigt eine Antwort nicht, die im Terminal steht.** Manche Agenten schreiben die Antwort erst am Ende eines Schritts; warten Sie ein paar Sekunden. Arbeiten mehrere Kanäle mit demselben Agenten in einem Ordner, zeigt der Chat die neueste Unterhaltung; wählen Sie die gewünschte im Menü ⋯ → <kbd>Sitzung fortsetzen…</kbd>.
- **„Sitzung fortsetzen…“ zeigt eine leere Liste.** In diesem Ordner gab es noch keine Unterhaltungen mit diesem Agenten, oder der Agent speichert seine Sitzungen inzwischen anders. „Neue Sitzung“ und „Letzte fortsetzen“ funktionieren trotzdem.
- **Ein Screenshot lässt sich nicht einfügen.** Klicken Sie zuerst in das Terminal des Agenten. Ist ein Bild in der Zwischenablage, aber es wird nichts eingefügt, speichern Sie den Screenshot als Datei und ziehen Sie ihn ins Fenster.
- **Ein Video kam ohne Einzelbilder an.** Dem System fehlt ein Codec für dieses Format. Der Agent hat den Pfad zum Video trotzdem bekommen; wandeln Sie es in MP4 oder WebM um, wenn Sie die Einzelbilder brauchen.
- **„Das ist kein Exportarchiv…“.** Wählen Sie die `.zip`, die der Dienst geschickt hat, ohne sie zu entpacken. Für Gemini muss der Takeout „Meine Aktivitäten“ enthalten.
- **„Die Gespräche im Archiv konnten nicht gelesen werden…“.** Der Dienst hat sein Exportformat geändert. Melden Sie es unter Issues auf GitHub; bis dahin können Sie die Unterhaltung als Text importieren: Speichern Sie sie als `.md`-Datei und wählen Sie sie unter <kbd>Gespräch importieren…</kbd>.
- **„kein Preis“ bei den Kosten.** Das Modell fehlt in der Preistabelle — fügen Sie es unter „Einstellungen → Flow → Modellpreise“ hinzu.
- **Der Computer ist aus oder nicht im Netzwerk.** Prüfen Sie, ob er eingeschaltet und sein Profil geöffnet ist, ob beide Geräte im selben Netzwerk oder VPN sind und ob seine Firewall den Port (UDP) durchlässt, der unter Einstellungen → Zugriff auf Flow steht.
- **„Ja“ und „Nein“ funktionieren nicht.** Die App hat die Optionen nicht erkannt und rät nicht. Wählen Sie mit den Tasten unter der Frage oder öffnen Sie das Terminal.
