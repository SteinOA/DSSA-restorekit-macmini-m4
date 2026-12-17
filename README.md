# DSSA Restorekit for Mac mini M4

Med dette verktøyet kan du gjenopprette macOS på en Mac mini M4 fra en Windows-PC, uten å låne en annen Mac. Det er laget for den som har satt inn en ny, tom SSD-modul i Mac-en og må installere macOS på nytt.

Stein Aune / DSSA gjorde dette 24. oktober 2026 på en Mac mini M4 (2024, Mac16,10) med en tom 2 TB-modul fra Expand Mac mini. Gjenopprettingen av macOS Sequoia 15.6.1 (24G90) tok 10 minutter og 55 sekunder, alle 133 kontrollpunkter endte med resultat 0, og Mac-en startet i oppsettsassistenten.

Verktøyet bygger på [RestoreKit](https://github.com/fcjr/restorekit) av Frank Chiarulli Jr. og libimobiledevice. Rettelsene fra DSSA gjelder USB-overgangene i Windows, streng kontroll av hvilken Mac som gjenopprettes, og den lokale tilkoblingen i siste fase av gjenopprettingen.

## Les dette først

**Gjenopprettingen sletter alt på SSD-en som sitter i Mac-en.** Den er laget for en tom erstatningsmodul. Den kan ikke klone eller redde data.

Gjør dette før du slår av Mac-en og bytter SSD:

1. Ta sikkerhetskopi, og kontroller at du kan lese den.
2. Kontroller at du kjenner e-postadressen til Apple-kontoen og kan logge inn.
3. Slå av Finn Mac: Systeminnstillinger → navnet ditt → iCloud → Se alle → Finn Mac. Aktiveringslås følger Mac-en og Apple-kontoen. Verken SSD-bytte eller dette verktøyet kan omgå den. Les mer hos [Apple](https://support.apple.com/en-ie/102541).
4. Følg [leverandørens veiledning](https://expandmacmini.com/pages/diy-guide) for demontering og montering. Vanlige NVMe-disker for PC passer ikke i Mac-ens modulplass.

Legg aldri passord inn i verktøyet eller i dette repoet.

## Hva som finnes her

Repoet har to deler:

| Mappe | Hva det er | Hvem det er for |
| --- | --- | --- |
| `engine/` | Den generelle kildekoden. Du velger selv hvilken Mac som skal gjenopprettes, for hver kjøring. | Den som vil bygge og prøve på sin egen Mac |
| `source/`, `bin/`, `ops/`, `results/` | Programmet og kildekoden som ble brukt 24. oktober 2026, med resultatene. Programmet godtar bare den ene Mac-en det ble laget for. | Dokumentasjon av forsøket som lyktes |

Den generelle utgaven er bygget og testet med programvaretester, men den er ennå ikke brukt til en fysisk gjenoppretting. Det finnes ingen ferdig installasjonspakke som gjør alt med ett klikk. En enkel Windows-veiviser er neste mål.

## Slik prøver du på din egen Mac

Dette krever at du kan bygge Windows-programmer fra kildekode og lese USB-identiteter. Les hele [prosedyren](docs/PROCEDURE.md) før du kobler til Mac-en.

1. Les [startveiledningen](docs/START-HERE.md). Der står det hva som er vist, og hva som gjenstår.
2. Bygg `engine/` etter [byggeveiledningen](docs/BUILD.md). Du trenger MSYS2 UCRT64 og Rust for Windows GNU. Kjør testene som ikke trenger Mac-en, først.
3. Last ned macOS-firmware (IPSW) fra Apple, og kontroller kontrollsummen. Firmwaren som ble brukt, står i [firmwaremetadata](docs/firmware-metadata.json).
4. Finn begge identitetene til Mac-en (`--ecid` og `--target-soc-ecid`), og kontroller at de hører til samme Mac. Verktøyet finner dem ikke automatisk ennå.
5. Klargjør driveren for siste fase (PID 1905) på PC-en. Planen for installasjon og opprydding må gjennomgås for hver PC. Bruk ikke den gamle, brede kommandoen `setup-driver`.
6. Sett Mac-en i DFU, og kjør én gjenoppretting mens du følger med.
7. Kontroller at Mac-en starter i oppsettsassistenten og viser riktig lagringsplass. Fjern deretter den midlertidige driveren og sertifikattilliten fra PC-en, også hvis forsøket feilet.

Skriv ned kildeversjonen, kontrollsummen for programmet, Windows-versjonen, Mac-modellen, modulen, firmwaren og resultatet. Hold identiteter og logger med serienumre private.

Bare Mac mini M4 (Mac16,10) med macOS 15.6.1 er prøvd. M4 Pro, Mac Studio, andre kapasiteter og andre macOS-versjoner er ikke prøvd.

## Forsøket som lyktes

- [Hvordan det ble gjort](docs/FREMGANGSMATE.md), trinn for trinn
- [Resultatet](docs/FORSOK9-RESULTAT.txt) og [kontrollpunktene](results/attempt9-restore-result.json)
- [Maskin, modul og firmware](docs/VERIFIED-CASE.md)
- [Rettelsen av den lokale porten](docs/NATIVE-PORT-RETTELSE.txt)
- [Bygging av det opprinnelige programmet](docs/BUILD-ARCHIVE.md)

Programmet ligger i `bin/windows-x64/restorekit.exe` med SHA256 `B59206BC8E7046FF696A87DF029BD919BCD6659E06E82D11DD940F67126D2F93`. Det godtar bare den opprinnelige Mac-en og er ikke ment for andre maskiner.

Etter forsøket ble den midlertidige driverpakken, sertifikattilliten og den private nøkkelen fjernet fra PC-en. Apples drivere og tjeneste ble beholdt, og antivirus og manipuleringsbeskyttelse var slått på. Oppryddingen er dokumentert i [results/attempt9-final-cleanup.json](results/attempt9-final-cleanup.json).

`archives/source-snapshot.zip` er en bytenøyaktig kopi av kildekoden i `source/`. Kontrollsummene står i `source-manifest.json`.

## Mer teknisk stoff

- [Tekniske notater](docs/TECHNICAL-NOTES.md): Apples USB-drivere, WinUSB i siste fase, tilkoblingen og identitetskontrollen
- [Hva testene viser](docs/VALIDATION.md), og hva de ikke viser
- [Diskmåling og planen for en Windows-pakke](docs/STORAGE-TEST-AND-USER-PACKAGE.md)
- [Bevis i maskinlesbar form](evidence/)

## Sikkerhet

Skanningene har funnet kjente sårbarheter i avhengigheter. Les [gjennomgangen](docs/SECURITY-REVIEW-2026-10-25.md) [avklaringen for arkivet](docs/SECURITY-TRIAGE-2026-10-26.md) og [vurderingen av engine/](docs/SECURITY-TRIAGE-ENGINE-2026-10-26.md) før du bygger eller deler en pakke. Sikkerhetsfeil meldes privat etter [sikkerhetspolicyen](SECURITY.md), ikke som offentlige saker.

Kontrollene kjører ved endringer og pull requests. Funn i `engine/` stopper kontrollen. Funn i den frosne koden i `source/` blir rapportert, men stopper den ikke, siden den koden ikke skal endres. Se [kontrollenes omfang](docs/SECURITY-CHECKS.md) og [resultatene i GitHub Actions](https://github.com/SteinOA/DSSA-restorekit-macmini-m4/actions).

## Lisens

RestoreKit er lisensiert under Apache-2.0, se [LICENSE.upstream](LICENSE.upstream) og [source/LICENSE](source/LICENSE). Windows-programmer som lenker inn usbmuxd statisk, blir samlede verk under GPL-3.0, se [LICENSE](LICENSE) og [NOTICE](NOTICE). Hvert bibliotek har sin egen lisensfil i kildemappen. DSSA-navnet erstatter ikke opphavsretten til de opprinnelige forfatterne.

Tidligere lå dokumentasjonen og den generelle kildekoden i [DSSA-Mac-mini-M4-Restore](https://github.com/SteinOA/DSSA-Mac-mini-M4-Restore). Det repoet er slått sammen med dette, og historikken er tatt vare på.
