# Tinta Correo — milestones

Status: 2026-12-21 · Current focus: M5 (Outlook migration); M6.1 MCP server and M6.2 new look landed early

| Milestone | Scope | State |
|---|---|---|
| M0 | Skeleton: model, MIME, iCalendar, store, commands, undo, UI (mail, month calendar, people), CLI, CI | done |
| M1 | IMAP (RFC 9051/3501: folders, sync, IDLE, flags, move) and SMTP (RFC 5321, STARTTLS/TLS via rustls), account setup, OS keychain, offline queue (Outbox really sends), HTML mail shown safely | done (M1.1–M1.6: IMAP, TLS, two-way sync, SMTP and the Outbox, accounts in the window, safe HTML) except IDLE, which moves to M3 with push and autodiscovery |
| M2 | Calendar: week and day views, recurrence (RRULE), time zones, reminders, CalDAV sync (RFC 4791), meeting invitations (iTIP/iMIP: accept, decline); contacts: vCard, CardDAV | done: recurrence (M2.1), day and week views (M2.2), time zones (M2.3), reminders (M2.4), two-way CalDAV sync (M2.5), meeting invitations (M2.6), contact cards and vCard (M2.7a), two-way CardDAV sync (M2.7b). Organizing meetings (sending invitations) stays in gap 13 |
| M3 | OAuth2 sign-in (Microsoft 365, Gmail), autodiscovery (RFC 6186, Mozilla ISPDB format), full-text search index, rules and filters, signatures, multiple accounts | in progress: autoconfiguration and IDLE (M3.1), OAuth2 for Gmail and Microsoft 365 (M3.2), several accounts (M3.3), the full-text search index (M3.4), rules (M3.5) done; Outlook.com checked; Gmail by app password, Google verification after the public release |
| M4 | Exchange. Microsoft Graph first, since Exchange Online switches EWS off (from 2026-10, fully 2027-04-01): the Graph client and token (M4.1), the Outlook calendar (M4.2), contacts (M4.3), mail for work accounts without IMAP (M4.4); then EWS for on-premises Exchange (M4.5, Thunderbird's MPL-2.0 `ews` crate, unmodified) | in progress: M4.1 (Graph client, Graph consent in the Microsoft sign-in) M4.2 (Outlook calendars, both ways), M4.3 (Outlook contacts, both ways), M4.4 (mail over Graph for work accounts without IMAP) and M4.5a (mail over EWS for on-premises Exchange, password sign-in) done; M4.5b (Autodiscover, EWS calendars and contacts both ways) done; M4.5c (NTLM sign-in) done |
| M5 | Migration from Outlook: import `.pst` and `.msg` (Microsoft Open Specifications MS-PST, MS-OXMSG); export; installers (Windows, macOS, Linux); user guide complete | Windows MSI done early (#20); Linux deb/rpm/AppImage and a Flatpak bundle manifest (`packaging/linux/flatpak-bundle.sh`, tintaoffice-web#14) done; M5.1 `.msg` import and M5.1b compressed-RTF bodies done; M5.2 `.pst` mail done (window, CLI); M5.2b `.pst` calendar and contacts done; M5.3 export (engine, CLI, the window's Export everything button) and the Outlook migration guide (`docs/outlook-migration.md`) done; AppImage `.zsync` done; macOS installer open |
| M6 | MCP server (agent control), PGP/S-MIME (including signing mail with an FNMT certificate), accessibility pass, translations | translations done early (uk, es, ca, gl, eu, it, fr, de, pl: #24–#27; native review pending); MCP server done early (M6.1, `docs/mcp.md`, for Vilna OS; `save_attachment` M6.1b; Open and Save in the window M6.2b); the new look done early (M6.2: themes, interface size, sizes after Fluent 2, one dialog frame and button, the folder tree, panes that give way, whole-message selection, plain-text links, calendars shown and hidden); the rest open |

## Current focus
M3: autoconfiguration and IDLE (M3.1), OAuth2 sign-in for Gmail and Microsoft 365 (M3.2) and several accounts with Favorites, signatures and Bcc (M3.3) landed, and so did the full-text search index with Outlook-style queries and scopes (M3.4) and mail rules (M3.5). Next, in order:

M4, decided 2026-10-30 (Graph first): M4.1 (client and token) and M4.2 (Outlook calendars both
ways) and M4.3 (Outlook contacts both ways) landed; a Microsoft account signed in before M4.1
signs in again once to give the calendar and contacts consent (done and checked on a real account
2026-11-01). M4.4, mail through Graph for work accounts whose IMAP is switched off, landed (Account
settings → Mail over Microsoft Graph). M4.5a, mail over EWS for an Exchange Server the organisation
runs itself, landed (Account settings → Exchange server (EWS), password sign-in); checked against
synthetic Exchange replies only, no real server yet. M4.5b landed: Autodiscover (Find the Exchange
server) and the Exchange calendars and contacts, both ways. M4.5c landed: NTLM sign-in, which many
on-premises servers require instead of Basic, tied to the server's certificate for Extended
Protection. Next: checking EWS against a real Exchange server when one is available.

M5 started 2026-11-03: M5.1, `.msg` import, and M5.1b, bodies Outlook kept only as compressed RTF,
landed, then M5.2, the mail of `.pst` archives (opened with the app or dropped on the window,
read in the background), and M5.2b, the calendars and contacts of `.pst` archives (series,
exceptions, zones, reminders; addresses, phones). M5.3 (2026-11-12): export of everything to
mbox, iCalendar and vCard (engine, CLI, and from 2026-11-13 the window's Export everything button), the
Outlook migration guide and the AppImage `.zsync`, all for Preview 4 (10 December).

Earlier: Google verification, decided 2026-10-28: Gmail signs in with an app password for now (offered first in Account settings, with a link to make one); browser sign-in stays as the second choice: the Google OAuth app is published unverified (2026-10-28, owner's step in the Cloud Console), so no 7-day re-sign-in, an "unverified app" page the app explains, and at most 100 Google users. Google's verification and the paid CASA assessment wait until after the public release and the first support sales. Outlook.com browser sign-in works on a real account (checked 2026-10-28).

Outside the milestones, for Vilna OS (2026-11-03): Correo as the GNOME desktop's mail and calendar app: `mailto:` links and files, one window per mailbox, its events in the clock panel and accounts from GNOME Settings (`docs/gnome.md`). On 2026-11-04 the owner decided that Vilna's assistant works with mail through Correo's own MCP server, not one of Vilna's, so accounts and secrets live only in Correo: M6.1 (`ibercorreo-cli mcp`, `docs/mcp.md`).

Suite plan revision 2 (2026-11-03, approved by the owner): Preview 3 for all five apps on
12 November (date decided 2026-11-03), then a closed beta in Spain. For Correo that means finishing M5 in November
(calendar and contacts from `.pst`, export, the Outlook migration guide, translated import status
texts); in stage 2 (December – January) a check against a real Exchange server at a pilot gestoría
and less memory on very large mailboxes (about 2 GB with 67,000 messages today); M6 in 2027.
Correo stays a preview without promotion in the public beta (February 2027).

Owner decisions of 2026-11-03 for the whole suite: Windows installers are signed with Certum Open
Source, registered at the start of January 2027 (Preview 3 and the closed beta ship unsigned, signed
builds before the February public beta); testers sign up for the closed beta with the form at
[tintaoffice.com/beta](https://tintaoffice.com/beta/), which also links a testers' guide. Correo
testers are welcome there, but Correo is not promoted.

Then M4 (Exchange) and M5 (Outlook migration) in stage 2 of the suite plan (December 2026 – January 2027), M6 in 2027. The suite-wide work (releases, Linux, signing, tests, user guides) is in the Tinta Office roadmaps of the sibling repos (`docs/tinta-roadmap.md`).

## Revision history
- 2026-10-22 — created with M0.
- 2026-10-22 — M0 done; M1.1 (IMAP protocol core) landed.
- 2026-10-22 — M1.2 (TLS connections, checked against Dovecot) landed.
- 2026-10-22 — M1.3 (two-way IMAP sync) landed.
- 2026-10-22 — M1.4 (SMTP sending and the Outbox) landed.
- 2026-10-22 — M1.5 (account settings, background Send/Receive, credential store) landed.
- 2026-10-22 — M1.6 (safe HTML mail) landed; M1 done, IDLE moved to M3; focus M2.
- 2026-10-22 — M2.1 (recurrence) landed.
- 2026-10-22 — M2.2 (day, work week and week views) landed.
- 2026-10-22 — M2.3 (time zones) landed.
- 2026-10-22 — M2.4 (reminders) landed.
- 2026-10-23 — M2.5a (CalDAV pull) landed; Current focus brought up to date.
- 2026-10-23 — M2.5b (CalDAV push) and M2.6 (meeting invitations) landed.
- 2026-10-23 — M2.7a (contact cards, vCard) landed.
- 2026-10-23 — M2.7b (CardDAV sync) landed; M2 done, focus M3.
- 2026-10-23 — M3.1 (autoconfiguration, IDLE) landed.
- 2026-10-23 — M3.2 (OAuth2 sign-in) landed.
- 2026-10-23 — M2.5b (CalDAV push) landed; M2.5 done.
- 2026-10-26 — M3.3 (several accounts) landed.
- 2026-10-26 — M3.3b (Favorites in the folder pane) landed.
- 2026-10-26 — M3.3c (signatures, Bcc, sync progress) landed.
- 2026-10-27 — Tinta Office roadmap review: M5 Windows MSI and M6 translations marked done early; Current focus lists M3.4, M3.5, the Outlook.com check and the Google verification decision.
- 2026-10-27 — M3.4 (full-text search index) landed; focus M3.5.
- 2026-10-27 — M3.5 (rules) landed.
- 2026-10-27 — `ibercorreo-cli sync` reads the credential store.
- 2026-10-28 — Gmail by app password first; Google verification deferred until after the public release and first sales; Outlook.com sign-in checked.
- 2026-10-28 — Gmail browser sign-in published unverified (choice between app password and Google sign-in).
- 2026-10-30 — M4 order: Microsoft Graph first, EWS last; M4.1 landed.
- 2026-10-30 — M4.2 landed.
- 2026-10-30 — M4.3 landed.
- 2026-11-01 — M4.4 landed.
- 2026-11-01 — M4.5a landed.
- 2026-11-01 — M4.5b: Autodiscover landed.
- 2026-11-01 — M4.5b: EWS calendars and contacts landed.
- 2026-11-01 — M4.5c: NTLM sign-in landed.
- 2026-11-03 — Flatpak bundle manifest for Linux (tintaoffice-web#14).
- 2026-11-03 — GNOME desktop integration for Vilna OS (clock panel, accounts from GNOME Settings).
- 2026-11-03 — M5 started: M5.1 `.msg` import landed.
- 2026-11-03 — M5.1b compressed-RTF bodies landed.
- 2026-11-03 — M5.2 `.pst` mail (engine, CLI) landed.
- 2026-11-03 — M5.2 `.pst` from the window landed.
- 2026-11-03 — M5.2b `.pst` calendar and contacts landed.
- 2026-11-04 — M6.1 MCP server landed (owner's decision: Correo's own MCP, independent of Vilna's).
- 2026-11-04 — contacts in GNOME (EDS address book) and the Send/Receive period landed.
- 2026-11-03 — Suite plan revision 2: M5 finishes in November, real Exchange check and memory in stage 2.
- 2026-11-03 — Owner decisions recorded: Preview 3 on 12 November, Certum signing from January, beta sign-up form on tintaoffice.com/beta.
- 2026-11-12 — M5.3 export (engine, CLI), migration guide, AppImage zsync landed.
- 2026-11-13 — M5.3 Export everything button landed.
- 2026-11-13 — M6.1b: attachment contents kept, `save_attachment` over MCP (Vilna OS #33 item 5).
- 2026-11-14 — M6.2b: Open and Save on each attachment in the reading pane.
- 2026-11-17 — Files attached to drafts (Attach file, dropped files, forwards, MCP `attach_file`).
- 2026-11-17 — Search index kept on disk: big mailboxes in a tenth of the memory.
- 2026-11-24 — M5: attachment files from `.pst` and `.msg` kept, and written in the mbox export.
- 2026-11-24 — The forgotten-attachment reminder before Send.
- 2026-11-24 — Search: date words and `in:` folders.
- 2026-11-24 — dragging appointments in the calendar.
- 2026-11-24 — work hours in the calendar.
- 2026-11-24 — working days and the first day of the week.
- 2026-11-24 — dragging all-day events and appointments in the month.

## Road to 100% (2026-12-16, levels approved by the owner)

Levels: **A** = public beta 4 Feb 2027, at least 90% of the essentials, signed builds. **B** = version 1.0, end of 2027, at least 90% of mainstream features. **C** = full parity, 2028 and later, mostly through upstream sync. Hours are upstream agent-hour estimates from `docs/gaps.md` where given. Task IDs match the owner's task board.

No upstream estimate exists for Correo; the planning estimate for full functionality is 250–450 h.

- **A:** big-mailbox work (150k-message memory probe, header-first fetch, COPYUID, undo snapshot cost); check the #108 fix on a real large Windows mailbox; macOS signing and notarisation; Google verification preparation only (submission is the owner's decision after the beta); Exchange pilot once a real tenant or partner exists; pt-PT/pt-BR review.
- **B:** meeting invitations; favourites order (menu; dragging missing); DNS SRV and CalDAV address; Google OAuth for calendar and contacts; Graph push and sends over 4 MB; accessibility pass; native review of all translations.
- **C:** EWS Kerberos, SyncFolderItems and streaming notifications; PGP and S/MIME (including FNMT); sender fonts; wider calendar and task features; plug-ins; mobile (after 1.0).

- 2026-12-20 — Big-mailbox probe (`cargo run --release -p ibercorreo-store --example memprobe -- 150000 FILE`, synthetic 150,000 messages, one Linux machine): an app start holds about 128 MB (headers only; the text stays on disk), one undo snapshot is a clone in about 2.5 ms, fifty snapshots add no measurable memory, and changing one message with fifty snapshots held takes microseconds. So the undo history costs nothing worth cutting at this size. Not measured: the search index on disk, a real server, Windows.
- 2026-12-24 — Same probe after conversations were grouped by `Message-ID`/`References`: the first version kept the ids as text in each message and an app start rose from 128 MB to 153 MB (every other message answering one). The message now keeps only 64-bit keys of those ids (`id_key`, `ref_keys`); the ids as text go with the content on disk (`Content::ids`), where a reply reads them. An app start is 139 MB (about 11 MB, 70 bytes a message, over the earlier figure), and grouping 150,000 messages into conversations takes about 80 ms. A message list is regrouped only when its messages change.

- 2026-12-21 — Status after Preview 5 (merged pull requests, not in a published build yet): `ibercorreo --version` prints the version (#124); a message moved with `UID MOVE` or `UID COPY` keeps its text and identity through `COPYUID` (#122, COR-A1); Google OAuth verification preparation in `docs/google-verification.md` and a "Tinta Correo and Google user data" section on the legal page (#122, tintaoffice-web#65, COR-A4; nothing submitted, CASA price unknown); 150,000-message probe (#123); `packaging/windows/bigmailbox-check.ps1` and `docs/graph-pilot.md` (#125, COR-A2 and COR-A5 step 1: the script has since been run on Windows, see the next entry; the checklist is no substitute for a pilot on a real work tenant); pt-BR interface separate from pt-PT (#120). Still open at level A: the #108 fix on a real large Windows mailbox, macOS notarisation, an Exchange pilot.
- 2026-12-21 — Windows check (iapc): the probe above ran with the same shape (150,000 synthetic messages save in 4.9 s, load in 0.33 s, one undo snapshot 1.3 ms). The owner's real large mailbox in the window: scrolling during Send/Receive did not freeze it; `ibercorreo.exe` held 312 MB in Task Manager (the owner did not say whether at start or after the sync).
