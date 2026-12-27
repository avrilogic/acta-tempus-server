ActaTempus für Windows (English below)
======================================

Für dich allein auf diesem PC
  acta-tempus.exe doppelt anklicken. Der Browser öffnet http://localhost:3000,
  dort legst du dein Konto an. Das Fenster offen lassen: Wer es schließt,
  beendet ActaTempus. Deine Daten liegen in %LOCALAPPDATA%\ActaTempus.

  Windows warnt beim ersten Mal, weil das Programm nicht signiert ist:
  "Weitere Informationen", dann "Trotzdem ausführen".

Für mehrere Leute oder ohne offenes Fenster
  "Terminal" als Administrator öffnen, in diesen Ordner wechseln:

    .\acta-tempus.exe install             nur für diesen PC
    .\acta-tempus.exe install --network   auch für andere im lokalen Netz
    .\acta-tempus.exe uninstall           entfernt den Dienst, nicht die Daten

  Aktualisieren: die neue Version entpacken und dort noch einmal "install".
  Die Daten des Dienstes liegen in %ProgramData%\ActaTempus.

Sichern
  Jeden Tag entsteht eine Kopie der Datenbank im Ordner "backups" bei den Daten.
  Alles zusammen, mit Dokumenten, an einen Ort deiner Wahl:

    .\acta-tempus.exe backup D:\Sicherung

ActaTempus for Windows
======================

For yourself on this PC
  Double-click acta-tempus.exe. The browser opens http://localhost:3000, where
  you create your account. Keep the window open: closing it ends ActaTempus.
  Your data is in %LOCALAPPDATA%\ActaTempus.

  Windows warns the first time, because the program is not signed: "More info",
  then "Run anyway".

For several people, or without an open window
  Open "Terminal" as administrator and change to this folder:

    .\acta-tempus.exe install             only for this PC
    .\acta-tempus.exe install --network   also for others in the local network
    .\acta-tempus.exe uninstall           removes the service, not the data

  Update: unpack the new version and run "install" there again.
  The data of the service is in %ProgramData%\ActaTempus.

Backup
  Every day a copy of the database is written to the folder "backups" beside the
  data. Everything together, with documents, to a place of your choice:

    .\acta-tempus.exe backup D:\Backup

Licence: Functional Source License 1.1, ALv2 Future License (LICENSE.txt). You
may use ActaTempus for yourself and in your company, but not sell it as a
competing product or service. It comes without any warranty. What it contains of others: THIRD-PARTY-NOTICES.txt.
