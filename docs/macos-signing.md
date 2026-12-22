# Підпис і нотаризація Tinta Correo для macOS (інструкція для власника)

`packaging/macos/package.sh` уже вміє підписувати (Developer ID) і нотаризувати DMG, застосунок і zip з CLI.
Без облікових даних він працює як раніше: підпис ad-hoc, без нотаризації. Справжню нотаризацію
ще не перевірено: акаунта Apple Developer немає, тож жодного разу не надсилалося нічого в Apple.

## Що взяти в акаунті Apple Developer (Apple Developer Program, 99 USD на рік)

1. **Сертифікат «Developer ID Application»** (developer.apple.com → Certificates → «+» → Developer ID Application).
   Створіть CSR у Keychain Access на Mac, завантажте `.cer`, двічі клацніть, щоб він потрапив у зв'язку
   ключів «login». Потрібен саме Developer ID Application (не «Apple Development» і не «Mac App Store»).
   Назву для `MACOS_SIGN_IDENTITY` покаже `security find-identity -v -p codesigning`:
   `Developer ID Application: Ім'я (TEAMID)`.
2. **Team ID**: 10 символів, у developer.apple.com → Membership details. Це `APPLE_TEAM_ID`.
3. **Пароль застосунку** (app-specific password): appleid.apple.com → Sign-In and Security →
   App-Specific Passwords. Це `APPLE_PASSWORD`; `APPLE_ID` — адреса Apple ID акаунта.

Зручніше один раз зберегти дані в зв'язці ключів Mac, щоб пароль не лежав у змінних:

```sh
xcrun notarytool store-credentials tinta-notary --apple-id "<Apple ID>" --team-id "<TEAMID>"
# попросить пароль застосунку; профіль «tinta-notary» лежить у зв'язці ключів
```

## Як запустити збірку

```sh
export MACOS_SIGN_IDENTITY="Developer ID Application: … (TEAMID)"
export APPLE_NOTARY_PROFILE=tinta-notary          # або APPLE_ID + APPLE_PASSWORD + APPLE_TEAM_ID
export IBERCORREO_GOOGLE_CLIENT_ID=… IBERCORREO_GOOGLE_CLIENT_SECRET=… IBERCORREO_MICROSOFT_CLIENT_ID=…
packaging/macos/package.sh --arch universal
```

Скрипт підписує з hardened runtime і міткою часу, відправляє zip застосунку, DMG і zip CLI в нотарну службу,
чекає «Accepted», робить stapling застосунку й DMG і перевіряє `spctl --assess`. Якщо Apple відхилить, у виводі
буде журнал відмови. `--no-notarize` пропускає нотаризацію навіть із обліковими даними.

Нотаризовані й підписані файли публікуйте замість ad-hoc DMG. Для іншого Mac перевірте:
`spctl --assess --type open --context context:primary-signature -vvv <файл>.dmg`
і що застосунок відкривається без «Open Anyway».

## Куди класти секрети

Нікуди в репозиторій. Сертифікат і профіль notarytool лежать у зв'язці ключів Mac; паролі й ключі OAuth
(`correo-google.env`) — лише в `~/dev/secrets/` з правами 600, як зараз. У GitHub Actions їх не додавайте,
поки Actions для macOS вимкнені.

## Hardened runtime і entitlements

`packaging/macos/entitlements.plist` порожній навмисно. Для Correo це правильно:

- застосунок на Rust, без JIT і без завантаження непідписаного коду, тож `allow-jit` та
  `disable-library-validation` не потрібні (їх слід додавати лише з причиною);
- пароль у Keychain (крейт `keyring`) працює без entitlement, бо застосунок поза sandbox і використовує
  зв'язку «login»; sandbox-entitlements і `keychain-access-groups` не потрібні;
- вхід через Google і Microsoft відкриває браузер командою `open` і слухає loopback-порт; вхідні й вихідні
  мережеві entitlements потрібні лише в sandbox, у hardened runtime їх нема;
- ключ `get-task-allow` не має бути в підписаному файлі (для Developer ID його немає).

Підпис змінює ідентичність застосунку, тому після першого оновлення з ad-hoc на Developer ID macOS
один раз знову спитає дозвіл на доступ до зв'язки ключів: це очікувано.

## Що звірено з документацією Apple (22.12.2026)

Підтверджено сторінками Apple
[Notarizing macOS software before distribution](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution),
[Customizing the notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)
і [Membership details](https://developer.apple.com/programs/whats-included/):

- вимоги до нотаризації: підпис сертифікатом **Developer ID** (не Apple Development, не ad-hoc), hardened runtime,
  захищена мітка часу, без `com.apple.security.get-task-allow`, SDK macOS 10.9+; те саме робить `package.sh`
  (`--options runtime`, `--timestamp`);
- підписувати Developer ID має власник акаунта (Account Holder);
- нотарна служба приймає zip, DMG і підписані pkg; stapling працює для `.app` і DMG, але не для zip і голого
  виконуваного файлу (тому CLI-zip лише нотаризується, Gatekeeper знаходить квиток онлайн);
- потрібен `notarytool` з Xcode 14 або новішого (`altool` не працює з 1 листопада 2023);
- `notarytool` приймає Apple ID з паролем застосунку (двофакторна автентифікація обов'язкова) або профіль зі
  зв'язки ключів, створений `xcrun notarytool store-credentials`; ліміт: 75 нотаризацій на добу;
- `stapler` завантажує квиток через CloudKit, тож потрібен інтернет (скрипт повторює спробу);
- членство коштує 99 USD на рік.

**Не підтверджено сторінками Apple, це висновок із коду й загальних знань:**

- рядок про створення сертифіката через CSR у Keychain Access: порядок кроків на developer.apple.com міг змінитися,
  йдіть за підказками сторінки Certificates;
- що Keychain (крейт `keyring`) і мережа не потребують entitlements поза sandbox, і що Developer ID-підпис
  змінює запит на доступ до зв'язки ключів: Apple цього не описує, перевірте на першій підписаній збірці;

Справжню нотаризацію, stapling і `spctl` перевірити можна лише з акаунтом на Mac.
