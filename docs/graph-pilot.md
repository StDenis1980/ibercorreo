# Pilot: mail over Microsoft Graph on hola@tintaoffice.com (COR-A5, step 1)

Scope: this checks the Graph mail path (M4.4) on a real Microsoft account of ours. It does **not**
replace a pilot on a work tenant with IMAP off and an admin-consent policy; that still needs a
partner (see `docs/roadmap.md`, level A). Owner's step: signing in needs a person at the window.

Setup (about 10 minutes, on a machine with a current build):
1. Account settings (gear) › Add account › **Microsoft**, address `hola@tintaoffice.com`.
2. Tick **Mail over Microsoft Graph**, then **Save and sign in**; approve the consent page.
   Write down what the consent page says about the publisher (unverified until MPN, January).

Checks (tick each, note the date and the build):
- [ ] Folders appear, with sub-folders; Inbox fills; the status bar shows progress.
- [ ] Mark a message read/flagged here; it changes in Outlook on the web (and the other way).
- [ ] Move a message to another folder here; it moves there and is not downloaded twice.
- [ ] Delete a message for good here; it is gone from Deleted Items on the server.
- [ ] Send a message with a 100 KB attachment to yourself; it arrives, one copy in Sent Items.
- [ ] Send one over 4 MB: it returns to Drafts with an explanation (known limit).
- [ ] Calendar: create an appointment here and see it in Outlook on the web; and the reverse.
- [ ] Contacts: add one here and see it in Outlook on the web.
- [ ] Turn the tick off and on: the mail is downloaded again, nothing is lost.
- [ ] Close and reopen the app: no new sign-in is asked for within the token's life.

Report failures as issues with the status-bar text. Nothing here sends mail content to Tinta Office.
