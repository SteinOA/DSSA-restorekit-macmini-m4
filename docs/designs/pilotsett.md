# Pilotsett for gjenoppretting av Mac mini M4 fra Windows

*   **Forfatter:** Stein Aune / DSSA
*   **Status:** Proposed
*   **Dato:** 2026-11-03

> Metoden er vist én gang: 24. oktober 2026 på én Mac mini M4, med en personlåst programversjon. Det generelle programmet i dette designet er ikke fysisk testet. Det har ny identifisering, ny driverinstallasjon og nye stoppunkter, og disse delene har aldri kjørt på en Mac.

--------------------------------------------------------------------------------

## Overview

Pilotsettet er en nedlastbar Windows-pakke som lar en erfaren testperson gjenopprette macOS 15.6.1 (24G90) på en Mac mini M4 (Mac16,10) med tom SSD, uten en ekstra Mac. Pakken består av et veiledet kommandolinjeprogram, driverinstallasjon med opprydding, og en norsk bruksanvisning.

Pakken utvikles i `SteinOA/DSSA-restorekit-macmini-m4` (tidligere `SteinOA/DSSA-Mac-mini-M4-Restore`), bygges i GitHub Actions og legges ut som en GitHub Release merket som pre-release.

Sluttmålet er en åpen pakke på GitHub som folk kan laste ned og bruke fra Windows, når de ikke har en annen Mac. Den er for en tom disk, eller en disk der alt skal slettes, så brukeren må ta eventuell backup først. Pilotsettet er første steg. Åpen utgave kommer etter minst én fullført restore med det generelle programmet, og repoet gjøres offentlig først når Stein gir klarsignal. Pilotens svar avgjør også om en grafisk veiviser kan bygges, og hvordan den må virke.

## The Problem

En eier av en Mac mini M4 som har satt inn en ny, tom SSD-modul, eller som skal slette disken, trenger normalt en annen Mac for å få macOS tilbake. Ikke alle har det. Fra Windows er dette vist én gang: 24. oktober 2026, på én Mac, med et program som var låst til den maskinen og krevde manuell håndtering av drivere og sertifikater.

Den generelle kildekoden løser ikke dette for andre i dag:

*   **Identitet:** Programmet krever to ECID-er før start. Den ene, SoC-ECID, vises først etter den første USB-overgangen, så en ny bruker har den ikke.
*   **Driver:** Den offentlige kildekoden har ingen driverpakke, installasjon eller opprydding. Pakken fra 24. oktober kan ikke gjenbrukes, fordi den private signeringsnøkkelen er slettet.
*   **Kontroller:** Kontrollene av eneste enhet, samme port og rett fastvare er ikke på plass i programmet. Noe av dette lå i private skript med faste verdier for én PC og én Mac.
*   **Bygging:** Ingen automatisk jobb bygger programmet.
*   **Bevis:** Flere av designvalgene hviler på forhold ingen har målt på maskinvaren. Loggene fra 24. oktober tyder på at M4 ikke oppgir serienummeret, se D4.

Feil her kan koste mye. Programmet sletter SSD-en i Mac-en det er koblet til, og kan ikke se fra DFU-modus om SSD-en er tom. En feil kan også etterlate drivere og sertifikattillit på brukerens PC.

Pilotsettet går foran en veiviser fordi et grafisk grensesnitt ikke gir ny kunnskap om maskinvaren. Prisen er at første versjon ikke passer for nybegynnere.

## Goals

Hvert mål skal kunne kontrolleres uten å hevde at maskinvaren er validert.

*   **Trygg stopp:** Feil modell, mer enn én Apple-enhet, feil SoC-ECID, manglende bekreftelse, avbrutt forbindelse og tidsavbrudd stopper alle programmet før `recovery_enter_restore`. Hvert tilfelle har en automatisk test.
*   **Rett fastvare:** Bare filen med festet SHA-256 for 24G90 godtas, og den kontrolleres før programmet åpner en USB-enhet. Størrelse og hash er bekreftet 03.11.2026 mot filen som ble brukt lokalt.
*   **Bekreftelse:** Sletting krever at testpersonen bekrefter målmaskin og sletting i programmet. `--yes` kan ikke erstatte dette, og bare modusen `Erase` er tilgjengelig.
*   **Rydding av PC:** Etter avbrudd i hvert installasjonstrinn finner oppryddingen og fjerner bare det pakken selv la til. Apples drivere og tjenesten på `127.0.0.1:27015` forblir uendret. Dette prøves med krasjtester på engangsmaskiner.
*   **Ingen ny restore av seg selv:** Programmet starter aldri en mislykket restore på nytt. Sending av deler på nytt omtales åpent, se åpne spørsmål.
*   **Sporbar pakke:** Hver utgave bygges fra ren kopi i GitHub Actions, med publisert SHA-256, kildekode, lisenser og komponentliste.
*   **Personvern:** Rapporten som kan deles, inneholder ikke ECID, serienummer eller lokale stier. Dette kontrolleres med en automatisk skanning.
*   **Veiledning underveis:** Programmet sier hele tiden på norsk hva brukeren skal gjøre, ut fra hvilken USB-modus Mac-en er i og hvor langt prosessen er kommet. Beskjedene er faste, ligger i programmet og virker uten AI.
*   **Hjelp fra AI:** `dssa report --ai` lager en renset tekst med en kort forklaring av situasjonen, som brukeren selv kan lime inn i en AI-tjeneste. Programmet sender ingenting selv.
*   **Bruksanvisning:** Norsk veiledning dekker forberedelser før Mac-en åpnes, DFU-trinn, hver stopp med status for Mac og PC, opprydding og hva som skal rapporteres.
*   **Pilot i tre trinn:** Pakken støtter (A) bare observasjon, (B) stopp i Recovery og (C) full restore, slik at en tester kan stoppe tidlig.

## Non-Goals

*   Validert produkt eller påstand om at pakken virker. En bestått programvaretest er ikke maskinvarevalidering.
*   Grafisk veiviser. Den vurderes etter pilottrinn A og B.
*   Vanlige brukere som målgruppe for denne utgaven.
*   Andre Mac-modeller, kapasiteter eller macOS-versjoner.
*   Sikring av data. Pakken er for tom SSD eller en disk som skal slettes, og er ikke et verktøy for kloning eller redning. Bruksanvisningen ber om backup før start, og sier at en Mac som ikke starter ofte ikke kan sikkerhetskopieres.
*   Omgåelse av Aktiveringslås, Secure Boot, SmartScreen eller signaturkontroll.
*   Medfølgende IPSW eller Apple-drivere.
*   Noen installasjon, sertifikatendring eller restore på Steins maskiner uten særskilt klarsignal.
*   AI bygget inn i programmet, eller AI som starter, fortsetter eller gjentar en restore, endrer drivere eller bekrefter `SLETT`. Innebygd AI kan vurderes etter piloten, se D5.

## Open Questions

Beslutningene om skriving før kontroll, WinUSB-omfang, signering, omsending og SmartScreen står under «Beslutninger» i den tekniske planen.

*   **Pilotansvarlig:** Hvem kjører piloten, og på hvilken Mac? Stein har ingen tilgjengelig Mac. Uten svar kan pakken bygges, men ikke prøves.
*   **Serienummer på M4:** Finnes det en annen kilde enn `SRNM`? Pilottrinn B skal logge alle feltnavn i maskinvareinfoen. Full restore venter ikke på svaret, se D4.
*   **Etter avbrudd:** Hvilken tilstand har Mac-en etter en stopp i Recovery, og hvordan kommer den tilbake til PortDFU? Dette kan bare måles på maskinvare.

## Technical Plan (Architecture)

Planen bygger videre på det eksisterende Rust- og C-programmet. Kommandoer, tilstander og kontroller nedenfor er forslag. Ingenting er bygget. Beslutningene **D1–D3** er beskrevet til slutt.

### Deler

| Del | Hva den gjør | Rettigheter |
|---|---|---|
| `restorekit-cli` (utvidet) | Fører testpersonen gjennom trinnene og viser hver stopp | Vanlig bruker |
| `restorekit` og `idevicerestore` (endret) | Identitetstilstand, USB-kontroller, stoppunkt og fastvarekontroll | Vanlig bruker |
| Driverhjelper (ny, egen exe) | Installerer, kontrollerer og fjerner bare pakkens egen driver og tillit | Administrator, startet med UAC for én handling |
| Oppryddingsregister (nytt) | Noterer hva som skal til å endres, før det endres | Mappe bare administrator kan skrive i |
| Rapport (ny) | Lager delbar rapport uten identifikatorer | Vanlig bruker |

Driverhjelperen tar bare én fast handling (`install`, `verify` eller `remove`). Den tar aldri filstier eller INF-innhold fra det vanlige programmet. INF-filen ligger fast i hjelperen.

### Kommandoer

```text
dssa preflight         kontrollerer Windows, Apple-drivere, porter og IPSW-hash; ingen USB-tilgang til Mac
dssa observe           pilottrinn A: leser USB-opplysninger, sender ingenting til Mac-en
dssa driver install    legger til driver og tillit, og kontrollerer resultatet
dssa restore --stop-at-recovery   pilottrinn B: stopper i Recovery uten å slette
dssa restore           pilottrinn C: full restore etter bekreftelse
dssa cleanup           fjerner pakkens egne endringer; kan kjøres når som helst
dssa report            lager rapport uten identifikatorer
dssa report --ai       samme rapport, med forklaring, klar til å limes inn i en AI-tjeneste
```

### Flyt

```text
preflight ─ driver install ─ DFU-trinn (manuelt)
                                 │
                     PortDFU F014, eneste Apple-enhet, port notert
                     testeren bekrefter hvilken Mac kabelen går til (D2)
                                 │  sender Ace3-fastvare            ← første skriving
                     SoC i DFU eller KIS (PID 1227 eller 1881): festes (samme port, ECID ulik kontrolleren)
                                 │  sender iBSS, LocalPolicy, iBEC; auto-boot false
                     Recovery ── STOPPUNKT
                       kontrollerer modus, ECID og port på nytt
                       avvik: stopp
                       ellers: brukeren skriver SLETT (D4)
                                 │  recovery_enter_restore
                     PID 1905: ECID-kontroll, restore_device         ← sletting
                                 │
                     Ferdig eller feil: aldri ny restore av seg selv
                                 │
                     Mac i oppsettsassistenten, USB frakoblet ─ cleanup ─ report
```

### Identitet

Dagens krav om to ECID-er på forhånd erstattes av en egen tilstand, `AwaitingFirstSoc`. Null brukes aldri som «ukjent», fordi koden tolker null som at filtrene skal skrus av (`idevicerestore.c:300-313`).

*   Etter at PortDFU-enheten forsvinner, godtas nøyaktig én enhet i DFU- eller KIS-modus (PID 1227 eller 1881; 1881 ble sett i kjøringen 24. oktober) med CPID 8132 og BDID 2A, ECID ulik kontrollerens og samme portbane.
*   Dukker det opp en annen Apple-enhet, stopper programmet. Da er det uklart hvilken Mac som er målet.
*   Den festede ECID-en brukes videre til USB-tjenesten på `127.0.0.1:27016`, som bare godtar PID 1905 med den identiteten (`usb.c:926`).

Dette er svakere enn to uavhengig kjente ECID-er, fordi portbane og rekkefølge ikke beviser at kontroller og SoC tilhører samme Mac. Ingen automatisk kontroll veier opp for dette. Det som står igjen er at Mac-en må settes i DFU for hånd, at den må være alene på kabelen, og testerens bekreftelse. Se D4.

### Stoppunkt

Stoppet legges i Recovery, før `recovery_enter_restore` (`idevicerestore.c:1536`). `FLAG_NO_RESTORE` er ikke nok, fordi det avslutter programmet i restore-modus og ikke kan gi en pause før overgangen.

*   En ny tilbakekalling fra C til Rust, kalt uten lås, svarer enten fortsett eller avbryt. Alt annet enn et uttrykkelig fortsett betyr avbryt.
*   Etter pausen kontrolleres modus og ECID på nytt.
*   Ved avbrudd forsøker programmet å sette `auto-boot` tilbake. Om det virker, må måles i pilottrinn B.

### USB-kontroller

*   Porten leses fra Windows sin `DEVPKEY_Device_LocationPaths`, via `nusb`, som også ser en sammensatt enhet som én. Hvor stabil den er mellom USB-moduser er ukjent, så den håndheves ikke ennå. `observe` skal registrere verdiene før kontrollen gjøres streng.
*   I KIS-modus (PID 1881) har Windows ingen ECID i enhetsoppføringen. Den første SoC-identiteten kommer derfor fra `irecv_event_cb`, og bussen leses bare ved start og ved stoppet i Recovery.
*   Alle Apple-enheter utenfor målet stopper kjøringen, også en iPhone.
*   `device::list` kalles ikke mens C-koden kjører, fordi den åpner enheter.

### Driver

Samme smale INF som virket 24. oktober beholdes, for `USB\VID_05AC&PID_1905` med innebygd `winusb.sys`. Apples tre drivere røres ikke, og `setup-driver` forblir deaktivert.

*   Installeres og kontrolleres før PortDFU. Ingen bytte underveis.
*   Tillit og pakke fjernes først etter endelig oppstart og frakobling, slik det ble gjort 24. oktober.
*   **D1:** hvordan katalogfilen signeres. **D3:** om bindingen må begrenses til målmaskinen.
*   Mislykket binding må gi egen melding. I dag gir den bare tidsavbrudd etter 300 sekunder (`usb.c:939-942`). Testen må vise at PID 1905 faktisk bruker pakkens driver.

### Opprydding

Oppryddingen stoler ikke på registeret alene. Den leser faktisk tilstand og fjerner bare det som stemmer med pakkens originale filnavn, INF-hash og sertifikat-avtrykk.

1.  Hensikten skrives til registeret før hver endring.
2.  Resultatet, for eksempel det tildelte `oemNN.inf`, skrives etter endringen.
3.  `dssa` sjekker registeret ved hver start og sier fra om noe er igjen.
4.  En frakoblet enhetsoppføring fjernes bare hvis den er nøyaktig målets PID 1905-oppføring og ikke er til stede. Forsøk 6 viste at slike oppføringer kan blokkere fjerning.
5.  `cleanup` kan kjøres flere ganger med samme resultat, også etter strømbrudd. Pakker med samme navn som ikke stemmer med hashen, røres ikke.

### Fastvare

`preflight` kontrollerer SHA-256 mot en verdi i programmet før noen USB-enhet åpnes. Hvis Apple avviser signering, stopper programmet med egen melding før `recovery_enter_restore`.

### Personvern

Rapporten bygges fra en liste over tillatte felt, ikke ved å fjerne ord fra loggen. Historikk skrus av i denne utgaven. Rå logg kan inneholde ECID, så den holdes lokalt og merkes som privat.

### Testing

| Nivå | Dekker | Dekker ikke |
|---|---|---|
| Rene funksjoner (Rust og C) | Identitetsregler, stoppvalg, fastvarehash, rapportfelt | USB |
| Simulert enhet | Rekkefølge av modus, stopp ved feil | Om rekkefølgen er lik ekte Mac |
| Engangsmaskiner i GitHub Actions | Installasjon, krasj i hvert trinn, opprydding | Windows 11, Secure Boot, ekte binding |
| Pilot trinn A, B og C | Ekte maskinvare | Andre PC-er og Mac-er enn de som testes |

Bare siste rad kan gi maskinvarebevis.

### Beslutninger

*   **D1 Signering av katalogfil: avgjort 03.11.2026, sertifikat per kjøring.** Driverhjelperen lager nøkkel og sertifikat på testerens PC, lager og signerer katalogfilen, og sletter nøkkelen før driveren installeres. Sertifikatet legges midlertidig i `LocalMachine\Root` og `TrustedPublisher`. Avtrykket noteres i oppryddingsregisteret før det legges til, og et krasj skal aldri etterlate nøkkel eller tillit uten at neste start finner det. Windows-verktøyet `makecat`/`Inf2Cat` følger ikke med Windows, så katalogfilen må lages med systemets API-er. Dette er ikke prøvd med Secure Boot og HVCI.
*   **D2 Skriving før kontroll: avgjort av Claude 03.11.2026 etter delegasjon fra Stein, manuell bekreftelse før første sending.** Programmet stopper ved mer enn én Apple-enhet. Testeren bekrefter hvilken Mac kabelen går til, før Ace3 sendes. Grunn: det koster ett trinn og dekker det tilfellet den automatiske vakten ikke ser, nemlig én feil Mac alene på kabelen. To kjøringer er forkastet fordi ID-en fra første kjøring kommer fra samme kabel og dermed ikke er uavhengig. Gjenværende risiko: en tester som bekrefter uten å sjekke kabelen, og at `auto-boot` ikke lar seg sette tilbake.
*   **D3 WinUSB-omfang: avgjort av Claude 03.11.2026 etter delegasjon fra Stein, INF på modellnivå pluss kontroll i programmet.** Windows-maskinvare-ID-en har ikke serienummer, så INF-en kan ikke treffe én bestemt Mac. Avgrensningen består av fire deler: pakken finnes bare under kjøringen, ingen annen Apple-enhet tillates, USB-tjenesten åpner bare den festede ECID-en, og grensesnittet må ha klasse FF/FE/02 og bulk-endepunkter. **Dette oppfyller ikke «kun målmaskinen» bokstavelig på Windows-nivå:** en annen Mac i PID 1905 ville fått WinUSB i det tidsrommet, men programmet ville ikke åpnet den. Binding til eksakt enhet er forkastet fordi Microsofts dokumenterte fremgangsmåte krever frakobling midt i en restore.

*   **D4 Serienummerkontroll: fjernet 03.11.2026 etter Steins begrunnelse, full restore låses ikke.** Loggene fra 24. oktober (én kjøring på én Mac, personlåst programversjon) viser ingen `SRNM` i Recovery og ingen serienummerlinje i restore-modus, så kontrollen ville trolig stoppet hver kjøring. Stein: pakken er for en Mac som ikke starter og uten data å ta vare på, og det finnes ikke noe annet alternativ. **Dette svekker målverifikasjonen sammenlignet med det opprinnelige kravet:** en feil Mac alene på kabelen, satt i DFU for hånd, blir slettet hvis testeren bekrefter uten å oppdage det. Programmet kan ikke se om SSD-en er tom. Bruksanvisningen må si dette rett ut. Skrivingen av serienummer er også fjernet, fordi en verdi uten noe å sammenligne med bare gir en falsk kontroll.

*   **D5 AI som hjelpemiddel: avgjort av Stein 03.11.2026, renset rapport brukeren limer inn selv.** AI kan forklare feil og svare på spørsmål, men styrer ingenting. Grunn: et overbevisende, men feil råd midt i en restore kan koste mye, og ECID og serienummer skal ikke sendes til en AI-tjeneste. Løsningen krever verken nøkkel, konto eller kostnad i programmet. Teksten sier at svar fra AI ikke går foran programmets beskjeder eller bruksanvisningen.

### Andre beslutninger tatt av Claude 03.11.2026

Stein ba om dette, og alle kan overprøves.

*   **Omsending:** Patch 0002 og 0005 beholdes, fordi de var i versjonen som virket 24. oktober. «Automatisk gjentakelse» defineres som å starte en restore på nytt, og det skjer aldri. Bruksanvisningen forteller om omsendingen, og rapporten teller den.
*   **SmartScreen:** Pilotsettet er usignert. «Kjør likevel» for en fil med kontrollert SHA-256 regnes som et valg for den ene filen, ikke som å skru av en beskyttelse. Det gjelder bare pilottestere og må stå i `SECURITY.md`. Funn fra antivirus betyr stopp, og SmartScreen skal aldri skrus av.
*   **Sikkerhetsvarsler:** PR #3 tas før arbeidet starter. Ingen pakke legges ut med uvurderte varsler.
*   **Historikk:** Skrus av i denne bygningen, fordi den lagrer identifikatorer.
*   **Patcher:** Ny C-kode legges i en ny patch, `0009`, slik `patches/README.md` beskriver.

### Holdt åpent, kan ikke avgjøres av Claude

*   **Pilotansvarlig og Mac:** avhenger av andre. Uten dette kan pakken bygges, men ikke prøves.
*   **Publisering av release:** Stein gir klarsignal når pakken er klar.

## Alternatives Considered

### Alternativ A: Grafisk veiviser nå

*   **Fordeler**: Nærmere sluttproduktet Stein ønsker. Enklere for vanlige brukere.
*   **Ulemper**: Gir ingen ny kunnskap om maskinvaren. Ett pilotsvar kan velte flyten.
*   **Grunn til at den ikke velges nå**: Stein valgte pilotsett først. Veiviseren kan senere bygges oppå samme kommandoer.

### Alternativ B: To ECID-er oppgitt av brukeren

*   **Fordeler**: Sterkest kontroll, og dagens kode støtter det.
*   **Ulemper**: Brukeren har ingen kilde til SoC-ECID før første overgang.
*   **Grunn til at den ikke velges**: Ikke mulig å bruke uten en tidligere kjøring.

### Alternativ C: To kjøringer

*   **Fordeler**: Beholder regelen om to ID-er i koden.
*   **Ulemper**: Ekstra DFU-runde, og retur til PortDFU er ikke målt.
*   **Grunn til at den ikke velges**: ID-en er ikke uavhengig, så kontrollen blir bare sterkere på papiret.

### Alternativ D: Sertifikat per utgave eller Microsoft-signering

*   **Fordeler**: Ingen nøkkel på testerens PC. Microsoft-signering endrer heller ikke rotlageret.
*   **Ulemper**: Per utgave krever at alle stoler på at nøkkelen ble forkastet. Microsoft krever EV-sertifikat og registrering.
*   **Grunn til at den ikke velges**: Stein valgte sertifikat per kjøring. Microsoft-signering bør vurderes på nytt før en utgave for vanlige brukere.

### Alternativ E: Innebygd WinUSB uten egen INF

*   **Fordeler**: Ingen sertifikat.
*   **Ulemper**: Må bindes mens restoren pågår, og Microsofts fremgangsmåte krever frakobling og ny tilkobling.
*   **Grunn til at den ikke velges**: Passer dårlig med en Mac midt i en restore.

### Alternativ F: Apples brede `setup-driver`, eller varig sertifikat

*   **Fordeler**: Færre trinn.
*   **Ulemper**: Endrer drivere for tidlige USB-moduser, eller etterlater varig tillit.
*   **Grunn til at den ikke velges**: Bryter faste krav.

### Alternativ H: Låse full restore til en kilde til serienummeret er funnet

*   **Fordeler**: Beholder kravet om at målverifikasjonen ikke svekkes.
*   **Ulemper**: Pakken kan ikke gjøre jobben den er laget for, kanskje aldri, og den krever en Mac til måling først.
*   **Grunn til at den ikke velges**: Stein: Mac-en starter ikke, har ingen data å ta vare på, og dette er eneste vei. Se D4.

### Alternativ G: Bare dokumentasjon, eller leverandøren kjører restoren

*   **Fordeler**: Minst risiko og ingen binærfil.
*   **Ulemper**: Løser ikke behovet for eiere uten Mac, og krever at leverandøren vil delta.
*   **Grunn til at den ikke velges**: Stein ønsker en pakke. Leverandøren er fortsatt en aktuell pilotpartner.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Sikkerhet:** Driverhjelperen kjører som administrator og tar bare faste handlinger. Den bruker ikke filstier fra vanlig bruker, avviser symbolske lenker og kontrollerer faktisk tilstand før den fjerner noe. Rest-risiko: Programfilen kan byttes av en annen prosess under samme bruker før UAC. Testeren må sjekke SHA-256 og UAC-navnet.
*   **Personvern:** ECID og serienummer holdes lokalt. Rapporten bygges fra en liste over tillatte felt. Apple får ECID ved signeringsforespørsel, slik en restore krever.
*   **Lisens:** Windows-binærfilen er et samlet GPL-3.0-verk. Hver utgave følger med kildekode, `NOTICE`, lisenser og komponentliste, inkludert libusb og OpenSSL fra MSYS2. `engine/NOTICE` rettes. IPSW og Apple-drivere følger ikke med.
*   **Tilbakeføring:** `dssa cleanup` skal alltid kunne kjøres. Tidsrom med tillit holdes så kort som den verifiserte fremgangsmåten tillater, altså til etter endelig oppstart.

--------------------------------------------------------------------------------

### Future Improvements

*   **Veiviser:** Tynt grafisk lag etter pilottrinn A og B.
*   **Signering:** Kodesignering og Microsoft-signering før en utgave for vanlige brukere.
*   **Flere konfigurasjoner:** Andre kapasiteter og macOS-versjoner, testet hver for seg.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Alt arbeid skjer på grenen `feature/pilotsett` i `SteinOA/DSSA-restorekit-macmini-m4`, med commit-adresse av typen noreply. Rekkefølgen under er også arbeidsrekkefølgen. Hvert trinn skal være grønt i CI før neste starter.

### Target Files to Create/Modify

#### 1. `.github/workflows/windows-build.yml` (Create)

*   **Type / Scope**: Byggejobb.
*   **Proposed Changes**: Bygger `restorekit-cli` og driverhjelperen med MSYS2 UCRT64 og `stable-x86_64-pc-windows-gnu` fra ren kopi, kjører `cargo test`, og lagrer SHA-256. Verktøyversjoner festes. Starter på endringer i `engine/`, patcher og vendorkode.

#### 2. `rust-toolchain.toml` og `engine/rust-toolchain.toml` (Create)

*   **Type / Scope**: Byggekonfigurasjon.
*   **Proposed Changes**: Fester Rust-versjon, slik at byggingen kan gjentas.

#### 3. `.github/workflows/identity-tests.yml` (Modify)

*   **Type / Scope**: Testjobb.
*   **Proposed Changes**: Legger til `usb.c`, `idevicerestore.c` og `patches/` som utløsere, slik at endringer der ikke går utestet.

#### 4. `engine/crates/restorekit/src/identity.rs` (Create)

*   **Type / Scope**: Rust-modul uten USB-kall.
*   **Proposed Changes**: Tilstandene `AwaitingController`, `AwaitingFirstSoc`, `SocPinned`, `Stopped(Reason)`. Rene funksjoner for hvilken enhet som godtas. Tester for feil modell, andre enheter og lik ECID.

#### 5. `engine/crates/restorekit/src/bus_guard.rs` (Create)

*   **Type / Scope**: Windows-USB-kontroll.
*   **Proposed Changes**: Leser Apple-enheter og portbane med `nusb`, uten å åpne enhetene og uten ny avhengighet. Grensesnitt `BusReader` med ekte og simulert variant. Reglene for hele kjøringen ligger i `pilot.rs`.

#### 6. `engine/crates/restorekit/src/firmware/pin.rs` (Create)

*   **Type / Scope**: Fastvarekontroll.
*   **Proposed Changes**: Kontrollerer størrelse og SHA-256 for 24G90 før USB åpnes. Hashen er en konstant, bekreftet 03.11.2026 mot en lokal fil.

#### 7. `engine/crates/restorekit/src/restore.rs` (Modify)

*   **Type / Scope**: Restore-styring.
*   **Proposed Changes**: Erstatter kravet om SoC-ECID på forhånd med tilstanden fra `identity.rs`. Beholder én enkelt restore på Windows. Beholder eksisterende tester og legger til negative tester. `validate_pilot_initial` beholdes for PID F014.

#### 8. `engine/crates/restorekit-sys/patches/idevicerestore/0009-dssa-first-soc-and-gate.patch` (Create)

*   **Type / Scope**: C-endring.
*   **Proposed Changes**: Etter at slettingen er godkjent, stopper ikke en løs USB-hendelse kjøringen. Tilbakekalling før `recovery_enter_restore`, kalt uten lås, der alt annet enn fortsett betyr avbryt. Festing av første SoC i `irecv_event_cb`, kontroll før Ace3-sending, kontroll av modus og ECID etter pausen, logging av alle feltnavn i maskinvareinfoen (uten verdier), og forsøk på å sette `auto-boot` tilbake ved avbrudd. Eksisterende vern ved `idevicerestore.c:373` endres bare slik at tilstanden er uttrykkelig.

#### 9. `engine/crates/restorekit-sys/src/lib.rs` og `build.rs` (Modify)

*   **Type / Scope**: Kobling mellom Rust og C.
*   **Proposed Changes**: Deklarerer tilbakekallingen. Oppsett av den festede ID-en i USB-tjenesten skjer etter festingen og synkronisert, ikke ved start som i dag (`restore.rs:317`).

#### 10. `engine/crates/restorekit-sys/vendor/usbmuxd/src/usb.c` (Modify)

*   **Type / Scope**: USB-tjeneste.
*   **Proposed Changes**: Fjerner identifikatorer fra logglinjer (`usb.c:823-826`). Gir egen melding når PID 1905 ikke har riktig driver. Godkjenningsregelen endres ikke.

#### 11. `engine/crates/restorekit/src/progress.rs` (Modify)

*   **Type / Scope**: Hendelser.
*   **Proposed Changes**: Versjonsnummer på hendelsene, typede stadier, feilkoder og modusoverganger. `UsbMode` får en egen verdi for PID 1905 i `device.rs`.

#### 12. `engine/crates/restorekit-cli/src/commands/dssa.rs` og `main.rs` (Create / Modify)

*   **Type / Scope**: Kommandoer.
*   **Proposed Changes**: `dssa preflight`, `observe`, `driver`, `restore`, `cleanup`, `report`. Kommandoene `revive` og `obliterate` og flagget `--yes` er ikke tilgjengelige i Windows-bygningen. Bekreftelsen `SLETT` krever tastatur, og avbrutt inndata betyr avbryt.

#### 13. `engine/crates/restorekit-cli/src/commands/restore.rs` (Modify)

*   **Type / Scope**: Eksisterende kommando.
*   **Proposed Changes**: Retter meldingen om å kjøre på nytt, slik at den peker på bruksanvisningen. Viser ikke ECID i bekreftelsen.

#### 14. `engine/crates/dssa-driver-helper/` (Create)

*   **Type / Scope**: Ny Rust-pakke, Windows-program for administrator.
*   **Proposed Changes**: Handlingene `install`, `verify`, `remove`. Fast INF-innhold i programmet. Lager nøkkel, sertifikat og katalog med de samme PowerShell-kommandoene som laget pakken 24. oktober (`New-SelfSignedCertificate`, `New-FileCatalog`, `Set-AuthenticodeSignature`), sletter nøkkelen før tillit legges til, legger til pakken med `pnputil` og kontrollerer resultatet. Rører aldri Apples pakker. Oppryddingen nekter mens en restore kjører.

#### 15. `engine/crates/dssa-driver-helper/src/journal.rs` (Create)

*   **Type / Scope**: Oppryddingsregister.
*   **Proposed Changes**: Skriver hensikt før og resultat etter hver endring, i `%ProgramData%\DSSA` med rettigheter bare for administratorer. Formatet er versjonert og inneholder ikke ECID.

#### 16. `engine/crates/restorekit/src/report.rs` (Create)

*   **Type / Scope**: Rapport.
*   **Proposed Changes**: Liste over tillatte felt: programhash, Windows- og Apple-driverversjon, modell, stadier, feilkoder, antall omsendinger, feltnavn i maskinvareinfoen, oppryddingsresultat. `--ai` legger til en fast forklaring av situasjonen og bruker samme liste over tillatte felt. Test med syntetiske ID-er som må mangle i begge variantene.

#### 17. `engine/crates/restorekit/src/error.rs` (Modify)

*   **Type / Scope**: Feilmeldinger.
*   **Proposed Changes**: Fjerner råd om `setup-driver` (`error.rs:141`) og legger til koder for hver stopp.

#### 18. `engine/crates/restorekit-cli/Cargo.toml` (Modify)

*   **Type / Scope**: Byggekonfigurasjon.
*   **Proposed Changes**: Windows-bygningen bruker `--no-default-features`, slik at historikk er av.

#### 19. `tests/windows/driver-lifecycle.ps1` og `.github/workflows/driver-lifecycle.yml` (Create)

*   **Type / Scope**: Tester på engangsmaskiner.
*   **Proposed Changes**: Installerer og fjerner pakken uten enhet, dreper programmet ved hver registergrense, kjører `cleanup` og krever at ingenting er igjen. Pakker med samme navn, men annen hash, må stå urørt. Tester aldri på brukerens PC.

#### 20. `tests/fixtures/` (Create)

*   **Type / Scope**: Syntetiske data.
*   **Proposed Changes**: Oppfunnede modusoverganger og USB-tekster for simulert enhet. Merkes som gjetning til pilotspor finnes.

#### 21. `.github/workflows/package-pilot.yml` og `packaging/` (Create)

*   **Type / Scope**: Pakking.
*   **Proposed Changes**: Lager ZIP med programmene, bruksanvisning, lisenser, komponentliste og SHA-256-fil, med kildekode som egen fil. Kjører skanning av identifikatorer. Lagrer pakken som byggeartefakt. Publiserer ikke av seg selv.

#### 22. `docs/PILOT-BRUKSANVISNING.md` og `docs/PILOT-RAPPORT-MAL.md` (Create)

*   **Type / Scope**: Norsk bruksanvisning.
*   **Proposed Changes**: Før Mac-en åpnes, forutsetninger, DFU-trinn, tabell over hver stopp med status for Mac, data og PC, opprydding, og hva som skal rapporteres. Sier tydelig at programmet ikke kan bevise hvilken Mac det er eller at SSD-en er tom, og at testeren selv må sikre at det er riktig Mac som er koblet til.

#### 23. `docs/PILOT-PROTOKOLL.md` (Create)

*   **Type / Scope**: Plan for maskinvaretest.
*   **Proposed Changes**: Presis liste over fysisk testing som gjenstår, delt på trinn A, B og C, med krav til bestått og avbruddsregler. Inkluderer alle maskinvareantakelser fra dette dokumentet.

#### 24. `docs/designs/pilotsett.md` (Create)

*   **Type / Scope**: Designdokument.
*   **Proposed Changes**: Dette dokumentet, etter ferdigstilling.

#### 25. `README.md`, `SECURITY.md`, `NOTICE`, `engine/NOTICE`, `docs/START-HERE.md`, `docs/TECHNICAL-NOTES.md`, `docs/BUILD.md`, `docs/VALIDATION.md` (Modify)

*   **Type / Scope**: Dokumentasjon.
*   **Proposed Changes**: Oppdaterer påstander om at ingen binærfil finnes, nye krav til identitet og SmartScreen, lisensoversikt og byggetrinn. `VALIDATION.md` får en tabell over påstand, type bevis og filhash, og en setning om at en ny bygging nullstiller status.

### Verification Plan

*   **Compilation/Build**: `cargo build --release --locked -p restorekit-cli -p dssa-driver-helper --target x86_64-pc-windows-gnu` i GitHub Actions.
*   **Unit Tests**: `cargo test --locked` på Windows, samt `./fixtures` og `./oracle` slik `docs/BUILD.md` beskriver.
*   **Static Analysis & Linting**: `cargo clippy -- -D warnings` på nye filer, Gitleaks, cargo-audit og ClamAV fra eksisterende jobb.
*   **Test Coverage Requirement**: Hver stoppgrunn har en test som viser at `recovery_enter_restore` ikke nås.
*   **E2E/Integration**: Driverlivssyklus på engangsmaskin. Maskinvare dekkes bare av `docs/PILOT-PROTOKOLL.md` og er ikke en del av CI.
*   **Ikke fysisk testet:** Ingen av disse beviser at pakken virker på en Mac.

--------------------------------------------------------------------------------

### Additional Resources

*   [Microsoft: WinUSB-installasjon](https://learn.microsoft.com/windows-hardware/drivers/usbcon/winusb-installation)
*   [Microsoft: Attestering av drivere](https://learn.microsoft.com/windows-hardware/drivers/dashboard/code-signing-attestation)
*   `concepts_brief.md`

--------------------------------------------------------------------------------

*Drafted with EGM*
