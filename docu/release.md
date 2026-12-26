# Versionen, Releases und Changelog

ActaTempus hat Versionsnummern nach
[Semantic Versioning](https://semver.org/lang/de/). `main` wird bei jedem Push
gebaut; ein Release ist ein Tag auf einem Stand von `main`, der den
Changelog öffentlich macht.

## Was wo steht

| Was                                                   | Wo                                                                  |
| ----------------------------------------------------- | ------------------------------------------------------------------- |
| Changelog (für die Menschen, die ActaTempus benutzen) | `CHANGELOG.md` (Englisch), `CHANGELOG.de.md` (Deutsch)              |
| Versionsnummer                                        | `webui/package.json` (und `webui/package-lock.json`)                |
| „Was ist neu“ in der App                              | `/changelog`, im Benutzermenü mit der laufenden Version             |
| Release mit Notizen                                   | Gitea → _Releases_ des Repositorys                                  |
| Windows-Paket                                         | als Datei am Gitea-Release, `acta-tempus-X.Y.Z-windows-x64.zip`     |
| Image                                                 | `<registry>/<name>/acta-tempus:X.Y.Z`, `:X.Y`, `:X`, `:latest`      |

Die Version in `backend/Cargo.toml` bleibt `0.0.0`. Der Bau des Images gibt
`APP_VERSION` mit: Ein Tag baut `0.3.0`, jeder andere Stand `0.3.0+<commit>`
(`image.yml`). Die Web-App zeigt sie im Benutzermenü und unter „Was ist neu“, das
Programm meldet sie Agenten (`serverInfo`) und in Meldungen an die Entwickler.
Offene Seiten merken daran, dass es eine neue Version gibt.

## Während der Arbeit

Jede Änderung, die man in der App bemerkt, bekommt eine Zeile in beiden Sprachen:
unter `## [Unreleased]` in `CHANGELOG.md` (`### New`, `### Improved`,
`### Fixed`) und unter `## [Unveröffentlicht]` in `CHANGELOG.de.md` (`### Neu`,
`### Verbessert`, `### Behoben`), aus Sicht der Menschen, die damit arbeiten,
nicht des Codes. „Was ist neu“ zeigt die Datei in der Sprache der Person. Erlaubt
sind Listenpunkte, `**fett**` und `` `Code` ``; mehr zeigt die App nicht an
(`webui/src/lib/changelog.ts`).

## Ein Release machen

1. In beiden Dateien `## [Unreleased]` bzw. `## [Unveröffentlicht]` in
   `## [X.Y.Z] – JJJJ-MM-TT` umbenennen und darüber wieder einen leeren Abschnitt
   anlegen.
2. Die Version in `webui/package.json` und `webui/package-lock.json` (beide Stellen
   oben) setzen, am einfachsten in `webui/` mit
   `npm version X.Y.Z --no-git-tag-version`, dazu `version` und `appVersion` in
   `deploy/helm/acta-tempus/Chart.yaml` (danach zieht der Chart das Image). Ein Test
   prüft beides und dass beide Changelogs einen datierten Abschnitt für diese Version
   haben.
3. Committen (`release: X.Y.Z`), pushen und warten, bis CI auf `main` grün ist.
4. Taggen und den Tag pushen:

   ```sh
   git tag -a vX.Y.Z -m "ActaTempus X.Y.Z"
   git push origin vX.Y.Z
   ```

Der Tag startet drei Läufe:

- `image.yml` baut das Image mit den Versions-Tags, ohne `sha-*`: Wer jeden Stand von
  `main` über einen Webhook ausrollt, bekommt durch den Tag keinen älteren.
- `release.yml` (`scripts/release-publish.mjs`) prüft Tag, `webui/package.json` und
  Changelogs und legt das Gitea-Release mit dem Abschnitt der Version an (oder
  ersetzt dessen Text): erst Englisch, nach einer Linie und **Deutsch** der deutsche
  Abschnitt, denn ein Release hat nur einen Text.
- `windows.yml` (`scripts/windows-package.mjs`) baut auf dem Linux-Runner das
  Windows-Programm, packt es mit Lizenz und den Lizenztexten aller Pakete in ein Zip
  und hängt es mit seiner Prüfsumme ans Gitea-Release. Auf `main` läuft derselbe Bau bei Änderungen am
  Backend, ohne etwas zu veröffentlichen; von Hand gestartet liegt das Zip als Artefakt
  am Lauf. Signiert ist das Programm nicht, Windows warnt beim ersten Öffnen.

Probelauf ohne Schreiben: `TAG=vX.Y.Z node scripts/release-publish.mjs --dry`.

Eine Vorabversion (`vX.Y.Z-rc.1`) bekommt ein Gitea-Release als Vorabversion mit dem
Abschnitt `## [X.Y.Z-rc.1]` oder, falls es ihn nicht gibt, `## [Unveröffentlicht]`,
und das Image bekommt nur seinen exakten Tag. In `webui/package.json` steht dabei
`X.Y.Z`.

## Zugänge

- Gitea-Release: das automatische Actions-Token (`secrets.GITEA_TOKEN`).
- Hat Gitea ein Zertifikat einer eigenen CA, steht deren PEM in der Variable
  `EXTRA_CA_CERT` des Repositorys; `release.yml` und `windows.yml` geben es Node mit.
