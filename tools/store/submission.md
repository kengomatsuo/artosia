# What is typed into Partner Center for a submission

Artosia's Store product is `9NTBWLQ5PBHN` (publisher matsuokengo). These texts go into the
submission by hand; the listing texts are `tools/store/listing/<code>.json`.

## Notes for certification (Additional testing information)

Artosia is a free, open-source worship presentation program: it puts song words, Bible verses and announcements on a church's projector. The source is at https://github.com/kengomatsuo/artosia (GPL-3.0-or-later). It has no account, no sign-in and no purchase.

How to try it. The first start asks six short questions (language, country, a Bible to download, where the church's songs are, which languages the church sings in, the projector), then shows what it is getting ready and says it is done: eight pages. Each question is already answered; press the main button on each page, or press "Skip setup" at the top right to go straight to the window. The Bible page has one Bible already picked, with its own copyright line shown: Next downloads it from ebible.org or the Beblia project, and Skip for now downloads nothing. In the window, press Ctrl K, type a Bible reference such as John 3:16 (the King James Version is built in) or a few letters of a song you have added, press Enter to open it in Preview, then press Show. With one monitor only the operator's window opens; with a second monitor the projector window fills it.

runFullTrust. Artosia is a classic Win32 desktop program written in Rust and packaged as MSIX. It draws its windows with Direct3D, starts its own helper programs from the package for the projector window and the live stream, and loads the GStreamer libraries bundled in the package to decode video. When PowerPoint is installed, it asks PowerPoint, through its automation interface (COM) and a small script run by Windows PowerShell, to draw or play a file the person added.

Phones. Phones are off until the person opens Phone at the bottom of the window and switches on "Let phones connect". The page then shows two QR codes; a phone opens either in its browser and installs nothing. "Watch" shows the words now on the projector, in a language each phone picks; it asks for no PIN and can change nothing. "Control and edit" changes slides, searches, and corrects announcements, birthdays and events; it needs the six-digit PIN shown on the computer, which is inside the QR code. Wrong PINs make a phone wait. To try it with one monitor: press Show on a verse, scan Watch, then scan Control and edit with the same or another phone and press Next.

Phones on other networks. A second switch on that page, "Phones can join from any network", is on by default but does nothing until phones are let in. The computer and the phones then each open outbound secure WebSocket connections (wss, port 443) to public relays of the Nostr network, run by volunteers. What passes between the computer and the phones is encrypted end to end with a key made from the code in the QR code (AES-256-GCM), so a relay cannot read it. The page such a phone opens is a static page at https://kengomatsuo.github.io/artosia/. No server of ours is used and nothing reaches us. With no internet, or with the switch off, the codes work on the local network only.

Firewall rule. The package declares one inbound rule, TCP 4780, for artosia.exe. Only phones on the same local network use it, for the web page the program serves while phones are let in. Phones on other networks never come in through it: their connections are the outbound ones above.

Microphone and camera. The microphone is used only while the person switches Listen on, or streams or records with the room's sound; speech is read on the computer itself, by a model the person downloads with a press, and what Listen hears is not sent. A camera is used only when the person picks one as the background behind the words. Privacy page: https://artosia.matsuokengo.com/privacy/

Songs from the internet. The program finds songs on Christian sites and shows the words of the one the person picks, with its source, before the person keeps it. No lyrics are in the package, and the page says that a church needs a licence to project them.

Updates and data. The Store edition never updates itself. It keeps the church's library in Documents\Artosia so that uninstalling does not delete a church's songs. The same program is also offered as a direct download at https://artosia.matsuokengo.com.

## Why the package needs runFullTrust (Submission options, restricted capabilities)

Artosia is a classic Win32 desktop application packaged with MSIX. It needs full trust to draw its windows with Direct3D through a native UI library, to start its own helper executables from the package (the projector window and the live stream run as separate processes), to load the bundled GStreamer libraries for hardware video decoding, to read songs from other programs' files the user picks, to have an installed PowerPoint draw or play a presentation the user added, and to serve phones on the local network.

## Fields

| Field | Value |
|---|---|
| Price | Free, all markets |
| Category | Productivity |
| Personal information | Yes, with the privacy page above |
| Website | https://artosia.matsuokengo.com/ |
| Support contact | https://github.com/kengomatsuo/artosia/issues |
| Copyright | Copyright (C) 2026 Kenneth Johannes Fang. GPL-3.0-or-later |
| Additional licence terms | Artosia is free software under the GNU General Public License, version 3 or later. Its source code is at https://github.com/kengomatsuo/artosia. It bundles GStreamer (LGPL) and other libraries listed in the repository. |

## Only the account's owner does these

- Accepting Microsoft's agreements.
- The age-rating questionnaire (it takes the owner's e-mail address).

## Age rating (IARC questionnaire, 2026-11-12)

The King James Version ships inside the program, and a Bible's text refers to violence, to sex and to wine. The questionnaire is answered the way the Microsoft Store's Bible apps answer it: scripture is not rating-relevant content.

| Question | Answer |
|---|---|
| App type | All other app types |
| Ratings-relevant content in the package | No |
| Users exchange content | No: nothing passes between users inside the program; a stream goes through another service |
| Online content | Yes: the Bibles offered for download and the backdrop pictures. No violent or sexual material, no offensive language, no drugs |
| Age-restricted products, location, purchases, rewards, browser, news or education | No |
| Ratings board or physical media | No |

Since these answers were given, Artosia also finds song words on Christian sites (online content, still Yes) and lets phones join. A phone that reads along can send nothing, and one that controls needs the PIN and acts for the church's own desk, so "Users exchange content" is read here as still No. The owner decides whether to answer again.

The ratings it produces: ESRB Everyone, PEGI 3, USK Everyone, IARC 3+, Microsoft 3+, Brazil, Chile and Russia all ages, with no content label.

Why this answer. The Store's own search was read on 2026-11-12, 22 queries in 7 markets (`~/Shared/research/artosia-store/ratings/`, `notes.md`): of 53 Bible apps, 26 of 27 are Everyone in the United States, 24 of 24 are PEGI 3, 18 of 19 are USK 0, 22 of 23 are free for all ages in Brazil and 17 of 18 in Russia. Olive Tree, the Watchtower Society's JW Library and the Latter-day Saints' Gospel Library are among them, and so are the two worship presentation programs found, Church Presenter and Praisenter. ESRB's own database rates a Windows title "The Bible" Everyone with no label.

A first pass answered literally (references to violence, to sex without detail, to sexual violence and to alcohol) and gave Teen, PEGI 12 with "Sexual Innuendo", USK 16 and Russia 18+: the ratings a lyrics finder for any song carries on the Store, and no Bible app. The owner asked why a worship program would carry those labels, and the research above answered it.

Saving the ratings takes a tick on "I hereby agree to the IARC Terms of Use and I agree that I am the age of majority in my jurisdiction". That tick is the owner's: the terms promise accurate answers, that the person is 18 or of age, that a ratings board may revise a rating, and they release and indemnify IARC (`https://web.iarcservices.com/terms`, read 2026-11-12). The answers are stored before the tick, so the page opens on the preview with the box and Save. A changed answer needs the tick again.
