# Changelog (Deutsch)

Was sich in ActaTempus ändert, für die Menschen, die damit arbeiten. Die
Versionen folgen [Semantic Versioning](https://semver.org/lang/de/). Die
englische Fassung steht in [CHANGELOG.md](CHANGELOG.md); beide haben dieselben
Versionen. Ein Tag `vX.Y.Z` auf `main` baut das Image und legt das Release in
Gitea an, Englisch und Deutsch (Ablauf: `docu/release.md`).

## [Unveröffentlicht]

### Neu

- **API-Schlüssel ohne Ablauf:** Unter „Gültig für“ gibt es jetzt auch „Unbegrenzt“. Ein solcher
  Schlüssel gilt, bis du ihn widerrufst, und nichts bleibt überraschend stehen. Vorgabe sind weiter
  90 Tage.
- **Nachrichten per Mail:** Unter **Mein Konto → Benachrichtigungen** wählst du, was auch per Mail
  kommt: sofort, einmal am Tag gesammelt oder nie. Ohne Wahl kommt sofort, worauf jemand wartet, etwa
  ein Urlaubsantrag. Bestätige dort einmal deine Adresse. Für den Betrieb: Das braucht einen
  Mailserver, und `ORIGIN` für die Links.
- **Du erfährst, wenn sich an deinem Konto etwas ändert:** Ein neues Passwort, eine neue Anmeldung
  oder ein neuer Zugang für ein Programm wird dir immer gemeldet, mit dem Rat, was zu tun ist, wenn
  du es nicht warst.

### Verbessert

- Mails mit einem Code sehen jetzt aus wie ActaTempus, hell und dunkel.
- **Agenten sagen, welcher Rechner zu ist:** Ist ActaTempus Desktop verbunden, gibt seinen Tag aber
  nicht frei, nennt dein Agent jetzt den Rechner und den Schalter, der aus ist, statt nur nichts zu
  finden.

### Behoben

- Die Überschriften der Projekttabelle überlappen nicht mehr.

## [1.0.0] – 2026-12-27

### Neu

- **Claude und ChatGPT ohne Schlüssel verbinden:** Du trägst die Adresse von ActaTempus dort ein, meldest
  dich im Browser an und klickst auf „Erlauben“. Unter **Profil → Programme** siehst du alles, was
  verbunden ist, jedes Gerät mit eigenem Namen, und kannst es dort wieder trennen. API-Schlüssel
  bleiben für Skripte und für Programme, die das nicht können.
- **Claude weiß, woran du am Rechner gesessen hast:** Mit ActaTempus Desktop kann dein Agent
  nachfragen, in welchen Programmen und Fenstern du gearbeitet hast, und findet, was noch nicht
  gebucht ist. Nur, wenn du es zweimal freigibst: im Desktop-Programm und mit dem Recht „Vom Rechner
  lesen“ unter **Profil → Programme**. ActaTempus reicht die Antwort nur durch und behält sie nicht.
- **Konto selbst löschen:** Unter **Mein Konto** löschst du dein Konto endgültig, mit deinem
  persönlichen Arbeitsbereich und jeder Organisation, in der sonst niemand ist. Vorher steht dort,
  was gelöscht wird. Was du in einer Organisation mit anderen erfasst hast, behält sie mit deinem
  Namen.
- **Impressum und Datenschutz:** Betreiber können ihre Seiten verlinken (`IMPRINT_URL`,
  `PRIVACY_URL`).
- **Fertiges Image für Docker und Kubernetes:** Jedes Release liegt unter
  `ghcr.io/avrilogic/acta-tempus`, niemand muss es mehr selbst bauen. Compose-Datei und Helm-Chart
  nehmen es von allein; wer selbst baut, setzt `IMAGE` oder `image.repository`.
- **Stempeln aus anderen Programmen:** Ein API-Schlüssel kann das neue Recht „Stempeln“ bekommen.
  ActaTempus Desktop stempelt dich dann ein und aus, auch nachträglich, wenn du offline warst.
  Das Recht ist aus, bis du es unter **Profil → Programme** einschaltest.
- **Organisationen selbst anlegen:** Bei der Registrierung wählst du „Für mein Team“, gibst der
  Organisation einen Namen und eine Adresse und lädst dann die anderen ein. Mit einem Konto geht
  das auch später, unter **Profil → Organisationen**.
- **Passwort vergessen:** Ein Code per E-Mail genügt für ein neues. Er bestätigt auch die Adresse
  bei der Registrierung. Beides gibt es, wo der Betreiber einen Mailserver einträgt.
- **Plätze:** Betreiber können festlegen, wie viele Personen eine Organisation haben kann. Unter
  **Einstellungen → Mitarbeiter** siehst du dann belegte und freie Plätze. Ohne Vorgabe bleibt es
  unbegrenzt. Auch eine Seite des Betreibers kann die Zahl setzen (`docu/seats.md`).
- **Anmelden ohne weiteres Passwort:** Wo der Betreiber einen Anmeldedienst eingerichtet hat,
  genügt ein Klick. Ein vorhandenes Konto lässt sich verbinden, und unter **Mein Konto** siehst du,
  womit es sich sonst noch öffnet.
- **Eigener Anmeldedienst für Organisationen:** Unter **Einstellungen → Anmeldung** verbindest du
  Microsoft Entra ID, Google Workspace, Keycloak oder einen anderen Dienst mit OpenID Connect. Eure
  Leute kommen dann mit dem Konto hinein, das sie bei euch schon haben, auf Wunsch nur noch so. Er
  öffnet eure Organisation, nie die anderen Organisationen derselben Person (`docu/providers.md`).

### Verbessert

- **Neue Lizenz:** ActaTempus steht jetzt unter der Functional Source License (FSL-1.1-ALv2). Du
  darfst es weiter selbst betreiben und ändern, auch in Firmen, aber nicht als Konkurrenzangebot
  verkaufen. Nach zwei Jahren wird jede Version Apache 2.0. Versionen bis 0.5.0 bleiben unter der
  AGPL-3.0.
- **Anmelden und Registrieren** haben ein neues, breiteres Aussehen. Von der Anmeldung kommst du
  über die Adresse deiner Organisation direkt zu ihr.
- **Pausen für Programme:** Sie sehen jetzt, wie lange der Timer wirklich lief, ohne seine Pausen.

### Behoben

- **Daten und Stunden auf Englisch:** Startseite, Wochenraster, Arbeitszeit, Kunden, Projekte, Team,
  Verträge und Screenshots zeigten auch in der englischen Oberfläche deutsche Daten und
  Dezimalkommas. Sie folgen jetzt der gewählten Sprache. Das gilt auch für Texte, die immer deutsch
  waren: die Einrichtung nach der Registrierung, die Hinweise der Schnellsuche, die
  Bildschirmaufnahme, Wochenstunden und Arbeitstage und einige Meldungen.
- **Fehlermeldungen auf Englisch:** Was der Server ablehnt, etwa ein falsches Passwort oder Urlaub,
  der sich überschneidet, kam immer auf Deutsch. Auch das folgt jetzt deiner Sprache.
- **Dezimalkomma auf Deutsch:** Auswertung, Projekte und die Budgets der Kunden schrieben Stunden
  mit Punkt.

## [0.5.0] – 2026-12-26

### Neu

- **ActaTempus unter Windows:** ein Programm, ohne Docker und ohne Datenbankserver.
  Ein Doppelklick startet es und öffnet den Browser; `install` richtet es als Dienst
  ein, auch für andere im lokalen Netz. Es kopiert seine Datenbank jeden Tag, und
  `backup` schreibt alles auf eine andere Platte.
- **Ohne PostgreSQL:** Eine einzelne Installation behält ihre Daten in einer Datei, wenn
  du keine Datenbank nennst. Für mehrere Server nebeneinander bleibt es PostgreSQL.
- **Von der Datei zu PostgreSQL:** `acta-tempus move-to postgres://…` nimmt alles mit, wenn
  eine Installation wächst: Menschen, Einträge mit ihrem Verlauf, Urlaub, API-Schlüssel.
  Alles oder nichts, und die Datei bleibt, wie sie war.
- **Eine Adresse für eure Organisation:** Dort melden sich eure Leute mit eurem Namen
  und Logo an und landen gleich in eurer Organisation, egal welche vorher offen
  war. Die Adresse steht unter **Einstellungen**, fertig zum Kopieren.
- **Bilder zur Buchung:** ActaTempus DVR schickt Bildschirmbilder, die du in
  seiner Galerie merkst, beim Buchen dieser Zeit mit. Sie liegen am Eintrag wie
  jeder andere Anhang. Der Schlüssel braucht das Recht „Buchen“.

### Verbessert

- **Schriften aus dem eigenen Haus:** ActaTempus lädt seine Schriften nicht mehr
  von Google.

### Behoben

- **Leere Seite während eines Updates:** Wer ActaTempus in den Sekunden öffnete,
  in denen eine neue Version übernahm, konnte eine leere Seite bekommen. Sie
  lädt sich jetzt von selbst neu.

## [0.4.0] – 2026-12-26

### Neu

- **Konten sperren:** Superadmins sperren und entsperren Konten unter
  Admin → Nutzer. Eine gesperrte Person ist sofort überall abgemeldet, kann
  sich nicht anmelden, und ihre API-Schlüssel gelten nicht, bis das Konto
  entsperrt ist. Gelöscht wird nichts, ein laufender Timer läuft weiter.

### Verbessert

- **Deutlich schneller:** ActaTempus hat einen neuen Motor. Eine Seite lädt
  jetzt nur noch, was sie zeigt, und ein Klick holt nicht mehr jedes Mal die
  Einträge der letzten 90 Tage. An der Bedienung ändert sich nichts, und
  niemand muss sich neu anmelden.

- **Einfacher zu betreiben:** ActaTempus ist jetzt ein einziges kleines
  Programm mit PostgreSQL daneben; Node und Valkey braucht es nicht mehr. Eine
  vorhandene Datenbank wird beim ersten Start übernommen.

- **Datumsauswahl:** Monat und Jahr wählst du jetzt in derselben Auswahlliste
  wie überall sonst, und in niedrigen Fenstern bleibt der Kalender ganz
  erreichbar.

- **Ein neues Passwort meldet deine anderen Geräte ab:** Änderst du dein
  Passwort, enden alle deine anderen Anmeldungen; das Gerät, an dem du es
  änderst, bleibt angemeldet. Setzt ein Admin das Passwort einer Person, ist
  sie überall abgemeldet. Ein laufender Timer läuft weiter.

### Behoben

- **Anmeldungen in der Datenbank:** Die Datenbank enthielt den Schlüssel jeder
  offenen Anmeldung im Klartext, eine Kopie davon genügte, um sie zu benutzen.
  Jetzt steht dort nur noch ein Hash. Deshalb muss sich niemand neu anmelden.

- **Geheimnisse in Meldungen:** Passwörter und Schlüssel in einer Meldung an
  die Entwickler werden jetzt vollständig geschwärzt, auch mit Leerzeichen
  oder Kommas darin, in verschachtelten Daten und unter Namen wie
  `db_password`. Bisher konnte ein Teil davon lesbar bleiben.

- **Tätigkeiten anderer Organisationen:** Einträge und Timer nehmen nur noch
  Tätigkeiten der eigenen Organisation an und keine negative Dauer.

- **API-Schlüssel:** Ist der Agent-Zugriff ausgeschaltet, sagt die Seite jetzt,
  wo er eingeschaltet wird; Org-Admins kommen mit einem Klick dorthin. Ein
  neuer Schlüssel bringt den fertigen Befehl für Claude Code mit, jeder Teil
  hat seinen eigenen Kopieren-Knopf.

- **Einrichtung:** Ein zweiter Kunde oder ein zweites Projekt, das du dort
  eintippst, wird jetzt auch angelegt; bisher ging es ohne Hinweis verloren.

- **Tagesübersicht auf Englisch:** Die Übersicht des Tages in der Navigation
  fehlte in der englischen Oberfläche.

- **Live-Abgleich nach einem Update der App:** Seiten, die während eines
  Updates von ActaTempus offen waren, bekamen Änderungen von anderen Geräten
  erst nach dem Neuladen mit. Sie verbinden sich jetzt selbst wieder und
  zeigen den aktuellen Stand.

- **Anmeldung:** Ein präparierter Link auf die Anmeldeseite konnte nach dem
  Anmelden auf eine fremde Website führen. Die Anmeldung führt jetzt immer auf
  eine Seite von ActaTempus.

## [0.3.0] – 2026-12-11

### Neu

- **Agenten pflegen Stammdaten:** Mit dem neuen Recht „Stammdaten“ legen
  Agenten Kunden, Projekte und Tätigkeiten an und ändern sie; gelöscht wird
  über Agenten nichts. In Team-Organisationen dürfen das nur Personen, die
  Stammdaten selbst verwalten. Jeder Schlüssel liest Projekte jetzt mit
  Budget, gebuchten Stunden, Leitung und Beschreibung, dazu Kunden und
  Tätigkeiten.
- **Verlauf der Stammdaten:** Projekte, Kunden und Tätigkeiten zeigen im
  Bearbeiten-Dialog, wer wann was geändert hat. Änderungen eines Agenten sind
  markiert und lassen sich zurücknehmen, solange niemand die Zeile seitdem
  geändert hat und nichts ein neu angelegtes Projekt, einen Kunden oder eine
  Tätigkeit schon verwendet.
- **Antworten auf deine Meldungen:** Meldungen gehen an postgate, das
  Postfach der Entwickler. Antworten sie, erledigen oder verwerfen sie eine
  Meldung, bekommst du eine Benachrichtigung, und die Antwort steht unter der
  Meldung in deinem Profil („Deine Meldungen“).

### Verbessert

- **Meldungen gehen nicht mehr von selbst nach Gitea:** Meldungen von Agenten
  und aus „Fehler melden“ landen zuerst in postgate. Dort prüft eine Person
  jede auf personenbezogene Daten (bearbeitet den Text, schwärzt den
  Screenshot) und leitet sie erst dann an Gitea weiter. Agenten der
  Entwickler sehen eine Meldung erst nach dieser Weiterleitung.
  Wiederholungen derselben Meldung werden ihr angehängt. Frühere Meldungen
  behalten ihr Gitea-Issue.
- **Schreibfenster in der persönlichen Organisation:** Ein Schlüssel darf dort
  jeden vergangenen Tag bearbeiten („Unbegrenzt“, für neue Schlüssel
  voreingestellt); nie die Zukunft und nie übertragene Einträge.
- **Kalender:** Die Stundenleiste der Woche zoomt wie die Achse eines
  Diagramms: nach unten ziehen streckt die Zeitachse, nach oben staucht sie,
  ein Doppelklick setzt sie auf 100 %. Ziehen auf freier Fläche oder mit der
  mittleren Maustaste verschiebt die Woche; ein Eintrag wird weiter selbst
  verschoben.
- Ändern sich Kunden, Projekte oder Tätigkeiten, laden die offenen Seiten
  aller Mitglieder der Organisation neu.

### Behoben

- Zeiterfassung: Die Einträge eines Tages im Wochenraster öffnen sich in
  einer Karte an der Zelle. Die Spalten verschieben sich nicht mehr, und auch
  bei langen Beschreibungen wird nichts abgeschnitten.
- Ein Projekt nimmt nur noch Kunden und Leitungen der eigenen Organisation
  an. Namen, Kürzel, Orte, Farben, Budgets und Beschreibungen werden auf ihre
  Grenzen geprüft, und das Kürzel eines Kunden entsteht beim Anlegen und
  Ändern auf dieselbe Weise.

## [0.2.0] – 2026-12-11

### Neu

- **Agenten:** Mit einem persönlichen API-Schlüssel (Profil → API-Schlüssel)
  arbeitet ein Agent wie Claude in ActaTempus mit: Er liest deinen Tag,
  beschreibt und teilt Einträge, bucht Lücken und startet, stoppt und wechselt
  den Timer. Was er ändert, trägt das Agenten-Zeichen und lässt sich
  zurücknehmen.
- **Fehler melden:** im Benutzermenü, auf Wunsch mit Bildschirmfoto. Meldungen
  von Menschen und Agenten gehen als Issue an die Entwickler.
- **Kalender:** Woche, Monat und Jahr mit deinen Einträgen. Einträge lassen
  sich mit der Maus verschieben, das Kontextmenü kann alles rückgängig machen.
  Die Zeitachse der Woche lässt sich strecken (bis 800 %), und beim Überfahren
  eines Eintrags zeigt eine Karte Projekt, Kunde, Zeiten und Beschreibung.
- **Urlaub:** Urlaub im Kalender eintragen, Urlaubskonto mit Übertrag und
  Jahreswechsel, Genehmigung durch die Organisation, Teamansicht und
  Urlaubsbescheinigung zum Drucken.
- **Arbeitszeit:** je Person Stempeluhr oder Erfassung aus den Einträgen. Der
  Wechsel zur nächsten Aufgabe lässt keine Lücke, Pausen bleiben Pausen, und
  die Tagesbilanz weist auf die Pausenregeln des Arbeitszeitgesetzes hin.
- **Timer:** läuft auf allen Geräten gleich, lässt sich mit einer früheren
  Startzeit beginnen und im Lauf ändern.
- **Datum und Uhrzeit:** eigene Eingabefelder, die Kurzformen über die Tastatur
  verstehen, mit Kalender und Zeitauswahl, auf dem Telefon als Blatt von
  unten.
- **Organisationen:** mehrere Organisationen je Konto, Einladungen und
  Beitrittslinks, Dokumente, Benachrichtigungen.
- **Sprache:** Oberfläche auf Deutsch und Englisch.

### Verbessert

- ActaTempus läuft mit PostgreSQL und Valkey in mehreren Instanzen
  nebeneinander (Docker Compose oder Kubernetes).
- Passwortmanager füllen nur noch die Anmeldung aus, keine anderen Felder.

### Behoben

- Abwesenheitstage gleichen sich auf null aus, halbe Feiertage halbieren das
  Soll.
- Nach der Registrierung geht es wieder auf die richtige Seite.

## [0.1.0] – 2026-09-05

### Neu

- Zeiterfassung mit Wochenraster und Timer, Projekte und Kunden mit Budget,
  Anwesenheit mit Stempeluhr, Feiertage, Export als Stundenzettel und
  Kostenkontrolle (Excel), Rollen und Rechte, Einrichtungsassistent.
