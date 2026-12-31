//! Tinta Office: the offer of a new version. Tinta Correo asks GitHub, where our releases are
//! published, for the list of releases: at start, at most once a day after an offer and never when
//! the person turned it off, and whenever they choose Check for updates. The request says nothing
//! about the person, not even the version they have. Nothing is downloaded or installed: Download
//! opens the download page on tintaoffice.com.
//!
//! This file keeps what is shown and reads GitHub's answer; `apps/ibercorreo/src/tinta_update_check.rs` makes the request.

use serde_json::Value;

/// A newer version than the one running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    /// The release's page on GitHub, with what is new.
    pub page: String,
}

/// What the update window says; nothing keeps it closed.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Nothing,
    Checking,
    Current,
    Failed,
    Offer(Offer),
}

/// The check's state between frames.
#[derive(Debug, Default)]
pub struct Updates {
    /// Whether this build can check: the desktop app sets it.
    pub available: bool,
    shown: Shown,
    asked: bool,
    due: bool,
}

impl Updates {
    /// Look for a new version. A check the person `asked` for also says that there is none, or
    /// that it failed; the one at start stays silent then.
    pub fn check(&mut self, asked: bool) {
        self.due = true;
        if asked {
            self.asked = true;
            self.shown = Shown::Checking;
        }
    }

    /// Whether a check should start now; true once for each request.
    pub fn take_due(&mut self) -> bool {
        std::mem::take(&mut self.due)
    }

    /// What a check came to.
    pub fn finished(&mut self, found: Result<Option<Offer>, String>) {
        let asked = std::mem::take(&mut self.asked);
        self.shown = match found {
            Ok(Some(offer)) => Shown::Offer(offer),
            Ok(None) if asked => Shown::Current,
            Err(_) if asked => Shown::Failed,
            _ => Shown::Nothing,
        };
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The person closed the window. A check still running then only reports a new version.
    pub fn close(&mut self) {
        self.asked = false;
        self.shown = Shown::Nothing;
    }
}

/// The address of the release list of `repo` (`owner/name`).
pub fn releases_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases?per_page=10")
}

/// The numbers of `v1.2.3` or `1.2.3`; `None` for any other text.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.').map(|n| n.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

/// The newest release in GitHub's list `json` when it is newer than `running`. Drafts don't
/// count; pre-releases do, because every Tinta preview is marked as one.
pub fn newer(json: &str, repo: &str, running: &str) -> Result<Option<Offer>, String> {
    let list: Vec<Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let running = numbers(running).ok_or("this build has no release number")?;
    let released = list.iter().filter(|r| r.get("draft").and_then(Value::as_bool) != Some(true));
    let newest = released.filter_map(|r| numbers(r.get("tag_name")?.as_str()?)).max();
    Ok(newest
        .filter(|n| *n > running)
        .map(|[a, b, c]| Offer { version: format!("{a}.{b}.{c}"), page: format!("https://github.com/{repo}/releases/tag/v{a}.{b}.{c}") }))
}

/// Each language's download page on tintaoffice.com (the site's `pages.py`); any other language
/// gets the English one.
const PAGES: &[(&str, &str)] = &[
    ("es", "https://tintaoffice.com/descargar/"),
    ("uk", "https://tintaoffice.com/uk/zavantazhyty/"),
    ("ca", "https://tintaoffice.com/ca/descarrega/"),
    ("ca-valencia", "https://tintaoffice.com/va/descarrega/"),
    ("gl", "https://tintaoffice.com/gl/descargar/"),
    ("eu", "https://tintaoffice.com/eu/deskargatu/"),
    ("fr", "https://tintaoffice.com/fr/telecharger/"),
    ("it", "https://tintaoffice.com/it/scarica/"),
    ("de", "https://tintaoffice.com/de/herunterladen/"),
    ("pl", "https://tintaoffice.com/pl/pobierz/"),
    ("ro", "https://tintaoffice.com/ro/descarca/"),
    ("cs", "https://tintaoffice.com/cs/stahnout/"),
    ("lt", "https://tintaoffice.com/lt/atsisiusti/"),
    ("pt", "https://tintaoffice.com/pt/transferir/"),
    ("pt-br", "https://tintaoffice.com/pt-br/baixar/"),
];

/// The entry for the language `lang` (`es`, `ca-valencia`, `pt_BR`…), else for its first part.
fn find<T: Copy>(table: &[(&str, T)], lang: &str) -> Option<T> {
    let full = lang.replace('_', "-").to_ascii_lowercase();
    let short = full.split('-').next().unwrap_or_default();
    let entry = |code: &str| table.iter().find(|(c, _)| *c == code).map(|(_, value)| *value);
    entry(&full).or_else(|| entry(short))
}

/// Where Download leads: the download page in the interface language `lang`.
pub fn download_page(lang: &str) -> &'static str {
    find(PAGES, lang).unwrap_or("https://tintaoffice.com/en/download/")
}

/// The option in the settings.
pub const AT_START: &str = "Check for new versions when the program starts";
/// Under the option: what the check asks for and what it does not send.
pub const NOTE: &str = "The program asks GitHub, where new versions are published, for the list of versions. GitHub sees your internet address, as any website does. Nothing about you or your documents is sent, and nothing installs by itself.";
/// The heading over the option.
pub const SECTION: &str = "Updates";
/// The menu item.
pub const CHECK: &str = "Check for updates…";
/// The offer's title.
pub const TITLE: &str = "A new version is available";
/// `{app}`, `{version}` and `{current}` are filled in.
pub const OFFER: &str = "{app} {version} is available. You have {current}.";
pub const DOWNLOAD: &str = "Download";
pub const LATER: &str = "Later";
/// Opens the release's page.
pub const NEWS: &str = "What’s new";
pub const CHECKING: &str = "Checking for a new version…";
/// `{current}` is filled in.
pub const CURRENT: &str = "You have the newest version, {current}.";
pub const FAILED: &str = "Could not check for a new version. Check the internet connection and try again.";
pub const CLOSE: &str = "Close";

const STRINGS: [&str; 13] = [AT_START, NOTE, SECTION, CHECK, TITLE, OFFER, DOWNLOAD, LATER, NEWS, CHECKING, CURRENT, FAILED, CLOSE];

/// `text` (one of the constants above) in the language `lang`, English when it has none. They are
/// translated here, not in the shared catalogues, so syncing with upstream never conflicts.
pub fn tr(lang: &str, text: &'static str) -> &'static str {
    let Some(i) = STRINGS.iter().position(|s| *s == text) else { return text };
    find(TRANSLATIONS, lang).and_then(|t| t.get(i).copied()).unwrap_or(text)
}

const TRANSLATIONS: &[(&str, [&str; 13])] = &[
    (
        "es",
        [
            "Buscar versiones nuevas al iniciar el programa",
            "El programa pide la lista de versiones a GitHub, donde se publican. GitHub ve su dirección de internet, como cualquier sitio web. No se envía nada sobre usted ni sobre sus documentos, y nada se instala solo.",
            "Actualizaciones",
            "Buscar actualizaciones…",
            "Hay una versión nueva",
            "{app} {version} ya está disponible. Usted tiene la {current}.",
            "Descargar",
            "Más tarde",
            "Novedades",
            "Buscando una versión nueva…",
            "Tiene la versión más reciente, {current}.",
            "No se pudo comprobar si hay una versión nueva. Revise la conexión a internet e inténtelo de nuevo.",
            "Cerrar",
        ],
    ),
    (
        "ca",
        [
            "Cerca versions noves en iniciar el programa",
            "El programa demana la llista de versions a GitHub, on es publiquen. GitHub veu la vostra adreça d'internet, com qualsevol lloc web. No s'envia res sobre vós ni sobre els vostres documents, i res no s'instal·la sol.",
            "Actualitzacions",
            "Cerca actualitzacions…",
            "Hi ha una versió nova",
            "{app} {version} ja està disponible. Teniu la {current}.",
            "Baixa",
            "Més tard",
            "Novetats",
            "S'està cercant una versió nova…",
            "Teniu la versió més recent, {current}.",
            "No s'ha pogut comprovar si hi ha una versió nova. Reviseu la connexió a internet i torneu-ho a provar.",
            "Tanca",
        ],
    ),
    (
        "gl",
        [
            "Buscar versións novas ao iniciar o programa",
            "O programa pide a lista de versións a GitHub, onde se publican. GitHub ve o seu enderezo de internet, como calquera sitio web. Non se envía nada sobre vostede nin sobre os seus documentos, e nada se instala só.",
            "Actualizacións",
            "Buscar actualizacións…",
            "Hai unha versión nova",
            "{app} {version} xa está dispoñible. Vostede ten a {current}.",
            "Descargar",
            "Máis tarde",
            "Novidades",
            "Buscando unha versión nova…",
            "Ten a versión máis recente, {current}.",
            "Non se puido comprobar se hai unha versión nova. Revise a conexión a internet e ténteo de novo.",
            "Pechar",
        ],
    ),
    (
        "eu",
        [
            "Bilatu bertsio berriak programa abiaraztean",
            "Programak GitHub-i eskatzen dio bertsioen zerrenda, han argitaratzen baitira. GitHub-ek zure interneteko helbidea ikusten du, edozein webgunek bezala. Ez da zuri edo zure dokumentuei buruzko ezer bidaltzen, eta ezer ez da bere kabuz instalatzen.",
            "Eguneraketak",
            "Bilatu eguneraketak…",
            "Bertsio berri bat dago",
            "{app} {version} eskuragarri dago. Zuk {current} duzu.",
            "Deskargatu",
            "Geroago",
            "Berritasunak",
            "Bertsio berri bat bilatzen…",
            "Bertsio berriena duzu, {current}.",
            "Ezin izan da egiaztatu bertsio berririk dagoen. Begiratu interneteko konexioa eta saiatu berriro.",
            "Itxi",
        ],
    ),
    (
        "uk",
        [
            "Перевіряти нові версії під час запуску програми",
            "Програма запитує список версій у GitHub, де їх публікують. GitHub бачить вашу інтернет-адресу, як і будь-який сайт. Нічого про вас чи ваші документи не надсилається, і ніщо не встановлюється само.",
            "Оновлення",
            "Перевірити оновлення…",
            "Вийшла нова версія",
            "Доступна {app} {version}. У вас {current}.",
            "Завантажити",
            "Пізніше",
            "Що нового",
            "Шукаю нову версію…",
            "У вас найновіша версія, {current}.",
            "Не вдалося перевірити, чи є нова версія. Перевірте з’єднання з інтернетом і спробуйте ще раз.",
            "Закрити",
        ],
    ),
    (
        "fr",
        [
            "Rechercher les nouvelles versions au démarrage du programme",
            "Le programme demande la liste des versions à GitHub, où elles sont publiées. GitHub voit votre adresse internet, comme tout site web. Rien sur vous ni sur vos documents n'est envoyé, et rien ne s'installe tout seul.",
            "Mises à jour",
            "Rechercher des mises à jour…",
            "Une nouvelle version est disponible",
            "{app} {version} est disponible. Vous avez la {current}.",
            "Télécharger",
            "Plus tard",
            "Nouveautés",
            "Recherche d'une nouvelle version…",
            "Vous avez la version la plus récente, {current}.",
            "Impossible de vérifier s'il existe une nouvelle version. Vérifiez la connexion internet et réessayez.",
            "Fermer",
        ],
    ),
    (
        "it",
        [
            "Cerca nuove versioni all'avvio del programma",
            "Il programma chiede l'elenco delle versioni a GitHub, dove vengono pubblicate. GitHub vede il suo indirizzo internet, come qualsiasi sito web. Non viene inviato nulla su di lei o sui suoi documenti, e nulla si installa da solo.",
            "Aggiornamenti",
            "Cerca aggiornamenti…",
            "È disponibile una nuova versione",
            "{app} {version} è disponibile. Lei ha la {current}.",
            "Scarica",
            "Più tardi",
            "Novità",
            "Ricerca di una nuova versione…",
            "Ha la versione più recente, {current}.",
            "Impossibile verificare se c'è una nuova versione. Controlli la connessione a internet e riprovi.",
            "Chiudi",
        ],
    ),
    (
        "de",
        [
            "Beim Start des Programms nach neuen Versionen suchen",
            "Das Programm fragt GitHub, wo neue Versionen veröffentlicht werden, nach der Versionsliste. GitHub sieht Ihre Internetadresse, wie jede Website. Es wird nichts über Sie oder Ihre Dokumente gesendet, und nichts wird von selbst installiert.",
            "Aktualisierungen",
            "Nach Aktualisierungen suchen…",
            "Eine neue Version ist verfügbar",
            "{app} {version} ist verfügbar. Sie haben {current}.",
            "Herunterladen",
            "Später",
            "Neuigkeiten",
            "Suche nach einer neuen Version…",
            "Sie haben die neueste Version, {current}.",
            "Die Suche nach einer neuen Version ist fehlgeschlagen. Prüfen Sie die Internetverbindung und versuchen Sie es erneut.",
            "Schließen",
        ],
    ),
    (
        "pl",
        [
            "Sprawdzaj nowe wersje przy uruchamianiu programu",
            "Program pobiera listę wersji z serwisu GitHub, gdzie są publikowane. GitHub widzi Twój adres internetowy, jak każda strona. Nie są wysyłane żadne informacje o Tobie ani o Twoich dokumentach i nic nie instaluje się samo.",
            "Aktualizacje",
            "Sprawdź aktualizacje…",
            "Dostępna jest nowa wersja",
            "Dostępna jest wersja {app} {version}. Masz {current}.",
            "Pobierz",
            "Później",
            "Co nowego",
            "Szukam nowej wersji…",
            "Masz najnowszą wersję, {current}.",
            "Nie udało się sprawdzić, czy jest nowa wersja. Sprawdź połączenie z internetem i spróbuj ponownie.",
            "Zamknij",
        ],
    ),
    (
        "ro",
        [
            "Caută versiuni noi la pornirea programului",
            "Programul cere lista versiunilor de la GitHub, unde sunt publicate. GitHub vede adresa dvs. de internet, ca orice site web. Nu se trimite nimic despre dvs. sau despre documentele dvs. și nimic nu se instalează singur.",
            "Actualizări",
            "Caută actualizări…",
            "Este disponibilă o versiune nouă",
            "{app} {version} este disponibil. Aveți {current}.",
            "Descarcă",
            "Mai târziu",
            "Noutăți",
            "Se caută o versiune nouă…",
            "Aveți cea mai nouă versiune, {current}.",
            "Nu s-a putut verifica dacă există o versiune nouă. Verificați conexiunea la internet și încercați din nou.",
            "Închide",
        ],
    ),
    (
        "cs",
        [
            "Hledat nové verze při spuštění programu",
            "Program se ptá na seznam verzí služby GitHub, kde se zveřejňují. GitHub vidí vaši internetovou adresu jako každý web. O vás ani o vašich dokumentech se nic neodesílá a nic se neinstaluje samo.",
            "Aktualizace",
            "Vyhledat aktualizace…",
            "Je k dispozici nová verze",
            "{app} {version} je k dispozici. Máte {current}.",
            "Stáhnout",
            "Později",
            "Co je nového",
            "Hledá se nová verze…",
            "Máte nejnovější verzi, {current}.",
            "Nepodařilo se zjistit, zda existuje nová verze. Zkontrolujte připojení k internetu a zkuste to znovu.",
            "Zavřít",
        ],
    ),
    (
        "lt",
        [
            "Paleidžiant programą ieškoti naujų versijų",
            "Programa paprašo versijų sąrašo iš „GitHub“, kur jos skelbiamos. „GitHub“ mato jūsų interneto adresą, kaip ir bet kuri svetainė. Nieko apie jus ar jūsų dokumentus nesiunčiama ir niekas neįdiegiama savaime.",
            "Naujinimai",
            "Ieškoti naujinimų…",
            "Yra nauja versija",
            "Yra {app} {version}. Jūs turite {current}.",
            "Atsisiųsti",
            "Vėliau",
            "Kas naujo",
            "Ieškoma naujos versijos…",
            "Turite naujausią versiją, {current}.",
            "Nepavyko patikrinti, ar yra nauja versija. Patikrinkite interneto ryšį ir bandykite dar kartą.",
            "Uždaryti",
        ],
    ),
    (
        "pt",
        [
            "Procurar novas versões ao iniciar o programa",
            "O programa pede a lista de versões ao GitHub, onde são publicadas. O GitHub vê o seu endereço de internet, como qualquer site. Não é enviado nada sobre si nem sobre os seus documentos, e nada se instala sozinho.",
            "Atualizações",
            "Procurar atualizações…",
            "Está disponível uma nova versão",
            "{app} {version} está disponível. Tem a {current}.",
            "Transferir",
            "Mais tarde",
            "Novidades",
            "A procurar uma nova versão…",
            "Tem a versão mais recente, {current}.",
            "Não foi possível verificar se há uma nova versão. Verifique a ligação à internet e tente novamente.",
            "Fechar",
        ],
    ),
    (
        "pt-br",
        [
            "Procurar novas versões ao iniciar o programa",
            "O programa pede a lista de versões ao GitHub, onde elas são publicadas. O GitHub vê o seu endereço de internet, como qualquer site. Nada sobre você ou seus documentos é enviado, e nada se instala sozinho.",
            "Atualizações",
            "Procurar atualizações…",
            "Há uma nova versão disponível",
            "{app} {version} está disponível. Você tem a {current}.",
            "Baixar",
            "Mais tarde",
            "Novidades",
            "Procurando uma nova versão…",
            "Você tem a versão mais recente, {current}.",
            "Não foi possível verificar se há uma nova versão. Verifique a conexão com a internet e tente novamente.",
            "Fechar",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_published_release_is_offered_only_when_it_is_newer() {
        const LIST: &str = r#"[
            {"tag_name":"v9.0.0","prerelease":true,"draft":true},
            {"tag_name":"nightly","prerelease":true,"draft":false},
            {"tag_name":"v0.9.0","prerelease":true,"draft":false},
            {"tag_name":"v0.10.0","prerelease":true,"draft":false}]"#;
        let offered = |running| newer(LIST, "owner/app", running).unwrap().map(|offer| offer.version);
        assert_eq!(offered("0.9.0").as_deref(), Some("0.10.0"));
        assert_eq!(offered("0.10.0"), None);
        assert_eq!(offered("1.0.0"), None);
        for broken in ["<html>", "{}", "", "[1"] {
            assert!(newer(broken, "owner/app", "0.9.0").is_err(), "{broken}");
        }
        assert_eq!(newer("[1, null, {}]", "owner/app", "0.9.0"), Ok(None));
    }

    /// The check at start speaks up only for a new version.
    #[test]
    fn only_an_asked_check_reports_that_there_is_nothing_new() {
        let offer = Offer { version: "2.0.0".into(), page: String::new() };
        for (asked, found, shown) in [
            (false, Ok(None), Shown::Nothing),
            (false, Err(String::new()), Shown::Nothing),
            (false, Ok(Some(offer.clone())), Shown::Offer(offer.clone())),
            (true, Ok(None), Shown::Current),
            (true, Err(String::new()), Shown::Failed),
            (true, Ok(Some(offer.clone())), Shown::Offer(offer.clone())),
        ] {
            let mut updates = Updates::default();
            updates.check(asked);
            assert!(updates.take_due() && !updates.take_due());
            updates.finished(found);
            assert_eq!(updates.shown(), &shown);
        }
        // Closed while it was running: no late "nothing new".
        let mut updates = Updates::default();
        updates.check(true);
        updates.close();
        updates.finished(Ok(None));
        assert_eq!(updates.shown(), &Shown::Nothing);
    }
}
