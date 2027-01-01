# Google OAuth verification: preparation

Status 2026-12-16: preparation only. Submitting the application and paying for the security
assessment wait until after the public beta and are the owner's decision (see `docs/roadmap.md`,
"Earlier: Google verification"). Until then the app is published unverified: at most 100 Google
users, an "unverified app" page that the app explains, and Gmail by app password as the first choice.

## What Google asks for (to check against Google's current pages before submitting)

Sign-in uses the restricted scope `https://mail.google.com/` (full IMAP and SMTP, `crates/net/src/oauth.rs`).
Restricted scopes need: a verified brand and domain, a public privacy policy, a scope justification,
a demo video, and a yearly third-party security assessment (CASA). The price and tier of that
assessment are **not known yet**: get quotes from Google's listed assessors before deciding.

## Facts for the justification (all true of the current code)

- Tinta Correo is a desktop mail client. Mail, contacts and calendar are kept on the user's own
  computer; the project runs no server that receives mail content.
- Why `mail.google.com/` and not a narrower scope: the app talks IMAP and SMTP to `imap.gmail.com` and
  `smtp.gmail.com`, and Google accepts OAuth for those protocols only with this scope. Narrower Gmail
  API scopes would need a different (API) mail backend.
- Tokens: kept in the operating system's keychain; refresh token used only to get access tokens for
  the signed-in account. Sign-in is the installed-app flow with PKCE on a loopback address.
- What is sent to Tinta Office: nothing by default. Error reports and the feedback button are opt-in,
  and carry no mail content.
- What is sent to GitHub: at start (can be turned off) the app asks for its own public list of releases,
  to offer a new version. The request says nothing about the user or the account.
- No advertising, no selling or sharing of data, no use of Google data to train models.
- Deleting data: remove the account in Account settings (deletes the local copy and the keychain
  entry); the user can also revoke access at myaccount.google.com/permissions.

## Checklist

| Item | State |
|---|---|
| Domain `tintaoffice.com` verified in Google Search Console | done (owner confirmed 2026-12-16) |
| Home page, privacy policy and terms on that domain (`/legal`) | exist; add a "Google user data" section (Limited Use statement) |
| Brand: app name, logo, support address `hola@tintaoffice.com` | ready |
| Scope justification text | draft below |
| Demo video (YouTube, unlisted) | script below; owner records or approves |
| Security assessment (CASA) quote | to obtain |
| Submission and payment | after the beta, owner's decision |

## Limited Use statement (for the privacy policy)

"Tinta Correo's use and transfer to any other app of information received from Google APIs will
adhere to the Google API Services User Data Policy, including the Limited Use requirements."

## Scope justification (draft)

"Tinta Correo is an e-mail client that reads and sends mail over IMAP and SMTP. Google supports OAuth
for IMAP and SMTP only with the scope https://mail.google.com/. The app uses it to list folders, read
messages, change flags, move and delete messages, and send messages on the user's behalf, exactly as
the user does in the window. All data stays on the user's device; nothing is sent to our servers."

## Demo video script (about 3 minutes, English)

1. Open Tinta Correo, Add account, type a Gmail address, choose browser sign-in.
2. Show Google's consent page and the scope it lists; approve.
3. Show the Inbox filling; open a message.
4. Flag a message, move one to Archive, delete one (shows folder and flag changes).
5. Write and send a message; show it in Sent.
6. Account settings: show Remove account and say the local copy and keychain entry are deleted.
7. Show the privacy policy page on tintaoffice.com.
