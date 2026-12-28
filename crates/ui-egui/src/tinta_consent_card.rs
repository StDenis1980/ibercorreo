//! Tinta Office: the first-start question about automatic error reports, drawn as a card in the
//! same design as the "What's new" window: a header washed with the app's colour (a shield badge,
//! the app's name, the question and a line saying the choice is free), three short points on what
//! the reports are for, what they hold and what they never hold, the legal line, and two buttons
//! of the same size and weight, Yes in the app's colour and No outlined. Esc and a click outside
//! do nothing: the window answers only when one of the two buttons is pressed, and nothing is
//! sent before that.
//!
//! The same file lives in all six Tinta apps. Its own strings are translated here (the title,
//! buttons and legal line come from the app's own translations, which cover every language the
//! app offers); a language without a row here reads English.

use egui::{Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

const MAX_WIDTH: f32 = 500.0;
const RADIUS: u8 = 14;

/// What the card needs from the app, already translated for the app's language.
pub struct Card<'a> {
    /// The app's language code (`es`, `ca-valencia`, `pt_BR`…), for the strings of this file.
    pub lang: &'a str,
    /// The app's name, as in its title bar.
    pub app: &'a str,
    /// The app's accent when its theme has one at hand; `None` takes the theme's selection colour
    /// from the window's visuals. The card's other colours always come from the visuals, which
    /// each app sets from its theme, and are corrected where they fall short of the contrast
    /// the card needs (4.5:1 for text, 3:1 for outlines and drawings).
    pub accent: Option<Color32>,
    /// The question.
    pub title: &'a str,
    /// The yes button's text.
    pub yes: &'a str,
    /// The no button's text.
    pub no: &'a str,
    /// Where the reports go, how long they stay, where to change it.
    pub rights: &'a str,
    /// Whether a report carries the last lines of the technical log.
    pub log: bool,
}

pub const SUB: &str = "It is your choice, and you can change it at any time.";
pub const P1_TITLE: &str = "Problems get fixed sooner";
pub const P1_TEXT: &str = "If the app crashes or stops responding, we find out and fix it, even if you never write to us.";
pub const P2_TITLE: &str = "Only technical details";
pub const P2_TEXT: &str = "The app version, the system, the language and where in the code the error happened.";
pub const P2_TEXT_LOG: &str =
    "The app version, the system, the language, where in the code the error happened and the last lines of the technical log.";
pub const P3_TITLE: &str = "Never your content";
pub const P3_TEXT: &str = "Never the text of your documents, file names, folders, e-mail addresses or passwords.";

/// The strings above, in the order of each row of [`TRANSLATIONS`].
const STRINGS: [&str; 8] = [SUB, P1_TITLE, P1_TEXT, P2_TITLE, P2_TEXT, P2_TEXT_LOG, P3_TITLE, P3_TEXT];

/// `es` for `es-ES`, `ca` for `ca-valencia`, `pt` for `pt_BR`.
fn base(lang: &str) -> String {
    lang.split(['-', '_']).next().unwrap_or(lang).to_ascii_lowercase()
}

/// `text` (one of the constants above) in `lang`, English when that language has no row.
pub fn tr(lang: &str, text: &'static str) -> &'static str {
    let full = lang.replace('_', "-").to_ascii_lowercase();
    let lang = base(lang);
    let Some(i) = STRINGS.iter().position(|s| *s == text) else {
        return text;
    };
    TRANSLATIONS
        .iter()
        .find(|(code, _)| *code == full)
        .or_else(|| TRANSLATIONS.iter().find(|(code, _)| *code == lang))
        .and_then(|(_, t)| t.get(i).copied())
        .unwrap_or(text)
}

/// Each language's translations, in the order of [`STRINGS`].
const TRANSLATIONS: &[(&str, [&str; 8])] = &[
    (
        "es",
        [
            "Es opcional y puede cambiarlo cuando quiera.",
            "Los fallos se corrigen antes",
            "Si la aplicación se cierra o deja de responder, nos enteramos y lo arreglamos, aunque usted no nos escriba.",
            "Solo datos técnicos",
            "La versión de la aplicación, el sistema, el idioma y el lugar del código donde ocurrió el error.",
            "La versión de la aplicación, el sistema, el idioma, el lugar del código donde ocurrió el error y las últimas líneas del registro técnico.",
            "Nunca su contenido",
            "Jamás el texto de sus documentos, los nombres de archivos, las carpetas, las direcciones de correo ni las contraseñas.",
        ],
    ),
    (
        "ca",
        [
            "És opcional i podeu canviar-ho quan vulgueu.",
            "Els errors es corregeixen abans",
            "Si l'aplicació es tanca o deixa de respondre, ens n'assabentem i ho arreglem, encara que no ens escriviu.",
            "Només dades tècniques",
            "La versió de l'aplicació, el sistema, l'idioma i el lloc del codi on s'ha produït l'error.",
            "La versió de l'aplicació, el sistema, l'idioma, el lloc del codi on s'ha produït l'error i les últimes línies del registre tècnic.",
            "Mai el vostre contingut",
            "Mai el text dels vostres documents, els noms de fitxers, les carpetes, les adreces de correu ni les contrasenyes.",
        ],
    ),
    (
        "gl",
        [
            "É opcional e podes cambialo cando queiras.",
            "Os fallos arránxanse antes",
            "Se a aplicación se pecha ou deixa de responder, decatámonos e arranxámolo, aínda que non nos escribas.",
            "Só datos técnicos",
            "A versión da aplicación, o sistema, o idioma e o lugar do código onde ocorreu o erro.",
            "A versión da aplicación, o sistema, o idioma, o lugar do código onde ocorreu o erro e as últimas liñas do rexistro técnico.",
            "Nunca o teu contido",
            "Nunca o texto dos teus documentos, os nomes de ficheiros, os cartafoles, os enderezos de correo nin os contrasinais.",
        ],
    ),
    (
        "eu",
        [
            "Aukerazkoa da, eta noiznahi alda dezakezu.",
            "Akatsak lehenago konpontzen dira",
            "Aplikazioa ixten bada edo erantzuteari uzten badio, jakingo dugu eta konponduko dugu, guri idatzi ez arren.",
            "Datu teknikoak soilik",
            "Aplikazioaren bertsioa, sistema, hizkuntza eta akatsa kodearen zein tokitan gertatu den.",
            "Aplikazioaren bertsioa, sistema, hizkuntza, akatsa kodearen zein tokitan gertatu den eta erregistro teknikoaren azken lerroak.",
            "Inoiz ez zure edukia",
            "Inoiz ez zure dokumentuen testua, fitxategi-izenak, karpetak, helbide elektronikoak edo pasahitzak.",
        ],
    ),
    (
        "uk",
        [
            "Це необов'язково, і ви можете змінити вибір будь-коли.",
            "Помилки виправляються швидше",
            "Якщо програма закриється або перестане відповідати, ми дізнаємося про це й виправимо, навіть якщо ви нам не напишете.",
            "Лише технічні дані",
            "Версія програми, система, мова та місце в коді, де сталася помилка.",
            "Версія програми, система, мова, місце в коді, де сталася помилка, й останні рядки технічного журналу.",
            "Ваш вміст лишається вашим",
            "Ніколи не надсилаються: текст ваших документів, назви файлів, папки, адреси електронної пошти й паролі.",
        ],
    ),
    (
        "it",
        [
            "È facoltativo e puoi cambiarlo quando vuoi.",
            "I problemi si risolvono prima",
            "Se l'app si chiude o smette di rispondere, lo veniamo a sapere e lo correggiamo, anche se non ci scrivi.",
            "Solo dati tecnici",
            "La versione dell'app, il sistema, la lingua e il punto del codice in cui si è verificato l'errore.",
            "La versione dell'app, il sistema, la lingua, il punto del codice in cui si è verificato l'errore e le ultime righe del registro tecnico.",
            "Mai i tuoi contenuti",
            "Mai il testo dei tuoi documenti, i nomi dei file, le cartelle, gli indirizzi e-mail o le password.",
        ],
    ),
    (
        "fr",
        [
            "C'est facultatif et vous pouvez changer d'avis à tout moment.",
            "Les problèmes sont corrigés plus vite",
            "Si l'application se ferme ou ne répond plus, nous le savons et nous le corrigeons, même si vous ne nous écrivez pas.",
            "Uniquement des données techniques",
            "La version de l'application, le système, la langue et l'endroit du code où l'erreur s'est produite.",
            "La version de l'application, le système, la langue, l'endroit du code où l'erreur s'est produite et les dernières lignes du journal technique.",
            "Jamais votre contenu",
            "Jamais le texte de vos documents, les noms de fichiers, les dossiers, les adresses e-mail ni les mots de passe.",
        ],
    ),
    (
        "de",
        [
            "Das ist freiwillig, und Sie können es jederzeit ändern.",
            "Probleme werden schneller behoben",
            "Wenn die App abstürzt oder nicht mehr reagiert, erfahren wir davon und beheben es, auch wenn Sie uns nicht schreiben.",
            "Nur technische Angaben",
            "Die App-Version, das System, die Sprache und die Stelle im Code, an der der Fehler auftrat.",
            "Die App-Version, das System, die Sprache, die Stelle im Code, an der der Fehler auftrat, und die letzten Zeilen des technischen Protokolls.",
            "Nie Ihre Inhalte",
            "Nie der Text Ihrer Dokumente, Dateinamen, Ordner, E-Mail-Adressen oder Passwörter.",
        ],
    ),
    (
        "pl",
        [
            "To dobrowolne i możesz to zmienić w każdej chwili.",
            "Problemy naprawiamy szybciej",
            "Jeśli aplikacja się zamknie lub przestanie odpowiadać, dowiemy się o tym i to naprawimy, nawet jeśli do nas nie napiszesz.",
            "Tylko dane techniczne",
            "Wersja aplikacji, system, język i miejsce w kodzie, w którym wystąpił błąd.",
            "Wersja aplikacji, system, język, miejsce w kodzie, w którym wystąpił błąd, i ostatnie wiersze dziennika technicznego.",
            "Nigdy Twoja zawartość",
            "Nigdy tekst Twoich dokumentów, nazwy plików, foldery, adresy e-mail ani hasła.",
        ],
    ),
    (
        "ro",
        [
            "Este opțional și puteți schimba oricând.",
            "Problemele se rezolvă mai repede",
            "Dacă aplicația se închide sau nu mai răspunde, aflăm și o reparăm, chiar dacă nu ne scrieți.",
            "Doar date tehnice",
            "Versiunea aplicației, sistemul, limba și locul din cod unde a apărut eroarea.",
            "Versiunea aplicației, sistemul, limba, locul din cod unde a apărut eroarea și ultimele rânduri din jurnalul tehnic.",
            "Niciodată conținutul dvs.",
            "Niciodată textul documentelor, numele fișierelor, dosarele, adresele de e-mail sau parolele.",
        ],
    ),
    (
        "cs",
        [
            "Je to dobrovolné a můžete to kdykoli změnit.",
            "Problémy se opravují dříve",
            "Když se aplikace zavře nebo přestane reagovat, dozvíme se o tom a opravíme to, i když nám nenapíšete.",
            "Jen technické údaje",
            "Verze aplikace, systém, jazyk a místo v kódu, kde k chybě došlo.",
            "Verze aplikace, systém, jazyk, místo v kódu, kde k chybě došlo, a poslední řádky technického záznamu.",
            "Nikdy váš obsah",
            "Nikdy text vašich dokumentů, názvy souborů, složky, e-mailové adresy ani hesla.",
        ],
    ),
    (
        "lt",
        [
            "Tai neprivaloma, ir bet kada galite tai pakeisti.",
            "Problemos sprendžiamos greičiau",
            "Jei programa užsidaro arba nustoja reaguoti, mes tai sužinome ir ištaisome, net jei mums nerašote.",
            "Tik techniniai duomenys",
            "Programos versija, sistema, kalba ir kodo vieta, kurioje įvyko klaida.",
            "Programos versija, sistema, kalba, kodo vieta, kurioje įvyko klaida, ir paskutinės techninio žurnalo eilutės.",
            "Niekada jūsų turinys",
            "Niekada ne siunčiamas jūsų dokumentų tekstas, failų pavadinimai, aplankai, el. pašto adresai ar slaptažodžiai.",
        ],
    ),
    (
        "pt",
        [
            "É opcional e pode alterá-lo quando quiser.",
            "Os problemas são corrigidos mais depressa",
            "Se a aplicação fechar ou deixar de responder, ficamos a saber e corrigimos, mesmo que não nos escreva.",
            "Apenas dados técnicos",
            "A versão da aplicação, o sistema, o idioma e o local do código onde ocorreu o erro.",
            "A versão da aplicação, o sistema, o idioma, o local do código onde ocorreu o erro e as últimas linhas do registo técnico.",
            "Nunca o seu conteúdo",
            "Nunca o texto dos seus documentos, os nomes de ficheiros, as pastas, os endereços de e-mail nem as palavras-passe.",
        ],
    ),
];

fn id() -> Id {
    Id::new("tinta.errorReportsCard")
}

/// Draw the card in a modal layer of its own. `Some(answer)` on the frame a button is pressed,
/// `None` while it waits. Esc and a click outside are not answers.
pub fn ask(ctx: &egui::Context, card: &Card<'_>) -> Option<bool> {
    egui::Modal::new(id()).frame(Frame::new()).show(ctx, |ui| contents(ui, card)).inner
}

/// The card itself, for an app whose own modal layer holds it: the framed window, laid out in
/// `ui`. `Some(answer)` on the frame a button is pressed.
pub fn contents(ui: &mut egui::Ui, card: &Card<'_>) -> Option<bool> {
    let style = ui.ctx().global_style();
    let c = Look::new(&style.visuals, card.accent);
    let screen = ui.ctx().content_rect();
    let width = MAX_WIDTH.min(screen.width() - 48.0).max(260.0);
    let frame = Frame::new()
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(RADIUS))
        .shadow(style.visuals.window_shadow)
        .inner_margin(Margin::ZERO);
    let lang = card.lang;
    frame
        .show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let mut answer = None;
            let top = CornerRadius { nw: RADIUS, ne: RADIUS, sw: 0, se: 0 };
            Frame::new().fill(c.header).corner_radius(top).inner_margin(Margin { left: 24, right: 24, top: 16, bottom: 20 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    badge(ui, &c);
                    ui.add_space(10.0);
                    ui.label(RichText::new(card.app).size(13.5).color(c.accent_text));
                });
                ui.add_space(12.0);
                // The title takes the first focus: it answers nothing, so an Enter pressed just as
                // the window appears cannot consent or refuse. Tab then reaches No, then Yes. A
                // screen reader reads it as soon as it appears (a polite live region).
                let title =
                    ui.add(egui::Label::new(RichText::new(card.title).size(23.0).color(c.text)).wrap().sense(Sense::focusable_noninteractive()));
                let key = Id::new("tinta.errorReportsCard.shown");
                if !ui.ctx().data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
                    ui.ctx().data_mut(|d| d.insert_temp(key, true));
                    title.request_focus();
                }
                ui.ctx().accesskit_node_builder(title.id, |node| node.set_live(egui::accesskit::Live::Polite));
                if title.has_focus() {
                    ui.painter().rect_stroke(title.rect.expand(3.0), 6.0, Stroke::new(2.0, c.accent_text), StrokeKind::Outside);
                }
                ui.add_space(10.0);
                Frame::new().fill(c.pill).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(tr(lang, SUB)).size(12.5).color(c.accent_text)).wrap());
                });
            });
            Frame::new().inner_margin(Margin { left: 24, right: 24, top: 20, bottom: 16 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let p2 = if card.log { P2_TEXT_LOG } else { P2_TEXT };
                point(ui, &c, Mark::Tick, tr(lang, P1_TITLE), tr(lang, P1_TEXT));
                ui.add_space(16.0);
                point(ui, &c, Mark::List, tr(lang, P2_TITLE), tr(lang, p2));
                ui.add_space(16.0);
                point(ui, &c, Mark::Lock, tr(lang, P3_TITLE), tr(lang, P3_TEXT));
                ui.add_space(14.0);
                ui.add(egui::Label::new(RichText::new(card.rights).size(12.0).color(c.weak)).wrap());
            });
            let line = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), line, Stroke::new(1.0, c.border));
            Frame::new().inner_margin(Margin { left: 24, right: 24, top: 14, bottom: 16 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // No, then Yes, in the order Tab takes them, pushed to the right edge. Yes is the
                // app's colour, No an outline of the same size, so neither hides.
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::left_to_right(Align::Center), |ui| {
                    let (wn, wy) = (button_width(ui, card.no), button_width(ui, card.yes));
                    ui.add_space((ui.available_width() - wn - wy - 10.0).max(0.0));
                    if button(ui, &c, card.no, false).clicked() {
                        answer = Some(false);
                    }
                    ui.add_space(10.0);
                    if button(ui, &c, card.yes, true).clicked() {
                        answer = Some(true);
                    }
                });
            });
            answer
        })
        .inner
}

/// The window's colours: Tinta Office's neutrals, light or dark, with the app's colour.
struct Look {
    card: Color32,
    header: Color32,
    pill: Color32,
    text: Color32,
    weak: Color32,
    border: Color32,
    accent: Color32,
    accent_text: Color32,
    accent_soft: Color32,
    on_accent: Color32,
}

impl Look {
    /// The theme's colours from `visuals`, each corrected to the contrast it needs.
    fn new(v: &egui::Visuals, accent: Option<Color32>) -> Self {
        let dark = v.dark_mode;
        let opaque = |c: Color32| Color32::from_rgb(c.r(), c.g(), c.b());
        let card = opaque(v.window_fill);
        let text =
            fix(opaque(v.text_color()), &[card, mix(card, opaque(accent.unwrap_or(v.selection.bg_fill)), if dark { 0.14 } else { 0.08 })], 7.0);
        let weak = fix(opaque(v.weak_text_color()), &[card], 4.5);
        let border = opaque(v.window_stroke.color);
        let raw = opaque(accent.unwrap_or(v.selection.bg_fill));
        let header = mix(card, raw, if dark { 0.14 } else { 0.08 });
        let pill = mix(card, raw, if dark { 0.26 } else { 0.15 });
        let accent_soft = mix(card, raw, if dark { 0.28 } else { 0.14 });
        // Written on the accent: the one of white and near-black that reads better; the accent
        // itself moves away from it when even that is under 4.5.
        let light = Color32::WHITE;
        let ink = Color32::from_rgb(0x14, 0x12, 0x12);
        let on_accent = if ratio(light, raw) >= ratio(ink, raw) { light } else { ink };
        let accent = fix(raw, &[on_accent], 4.5);
        // The accent as text and lines: on the header, the pill, the soft circle and the card.
        let accent_text = fix(raw, &[header, pill, card, accent_soft], 4.5);
        let border = fix(border, &[card], 1.0);
        Look { card, header, pill, text, weak, border, accent, accent_text, accent_soft, on_accent }
    }
}

/// WCAG contrast ratio of two opaque colours, 1 to 21.
pub fn ratio(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `fg` moved toward black or white (whichever reaches it) until it has `min` contrast against
/// every colour in `on`; unchanged when it already has.
fn fix(fg: Color32, on: &[Color32], min: f32) -> Color32 {
    let ok = |c: Color32| on.iter().all(|b| ratio(c, *b) >= min);
    if ok(fg) {
        return fg;
    }
    let darker = on.iter().all(|b| ratio(Color32::BLACK, *b) >= min)
        && on.iter().map(|b| ratio(Color32::BLACK, *b)).sum::<f32>() >= on.iter().map(|b| ratio(Color32::WHITE, *b)).sum::<f32>();
    let toward = if darker || !on.iter().all(|b| ratio(Color32::WHITE, *b) >= min) { Color32::BLACK } else { Color32::WHITE };
    let toward = if on.iter().all(|b| ratio(toward, *b) >= min) {
        toward
    } else if toward == Color32::BLACK {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    for step in 1..=20 {
        let c = mix(fg, toward, step as f32 / 20.0);
        if ok(c) {
            return c;
        }
    }
    toward
}

/// `a` moved `share` (0 to 1) of the way to `b`.
fn mix(a: Color32, b: Color32, share: f32) -> Color32 {
    let s = share.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * s).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// The app's badge: a rounded square in its colour with a shield and a tick, "looked after".
fn badge(ui: &mut egui::Ui, c: &Look) {
    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, c.accent);
    let m = rect.center();
    let shield = vec![
        pos2(m.x - 7.0, m.y - 7.0),
        pos2(m.x, m.y - 9.5),
        pos2(m.x + 7.0, m.y - 7.0),
        pos2(m.x + 7.0, m.y + 1.0),
        pos2(m.x, m.y + 9.5),
        pos2(m.x - 7.0, m.y + 1.0),
    ];
    painter.add(egui::Shape::convex_polygon(shield, c.on_accent, Stroke::NONE));
    let tick = Stroke::new(1.8, c.accent);
    painter.line_segment([pos2(m.x - 3.2, m.y - 0.2), pos2(m.x - 0.8, m.y + 2.4)], tick);
    painter.line_segment([pos2(m.x - 0.8, m.y + 2.4), pos2(m.x + 3.4, m.y - 3.0)], tick);
}

#[derive(Clone, Copy)]
enum Mark {
    Tick,
    List,
    Lock,
}

/// One point: a small picture in a soft circle of the app's colour, its title and its sentence.
fn point(ui: &mut egui::Ui, c: &Look, mark: Mark, title: &str, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
        let p = ui.painter();
        p.circle_filled(rect.center(), 15.0, c.accent_soft);
        let m = rect.center();
        let stroke = Stroke::new(1.7, c.accent_text);
        match mark {
            Mark::Tick => {
                // A tick: it is fixed.
                p.line_segment([pos2(m.x - 5.0, m.y + 0.5), pos2(m.x - 1.5, m.y + 4.0)], stroke);
                p.line_segment([pos2(m.x - 1.5, m.y + 4.0), pos2(m.x + 5.5, m.y - 4.0)], stroke);
            }
            Mark::List => {
                for dy in [-4.5_f32, 0.0, 4.5] {
                    p.line_segment([pos2(m.x - 5.0, m.y + dy), pos2(m.x + 5.0, m.y + dy)], stroke);
                }
            }
            Mark::Lock => {
                let body = egui::Rect::from_center_size(pos2(m.x, m.y + 2.5), vec2(11.0, 8.0));
                p.rect_stroke(body, 2.0, stroke, StrokeKind::Middle);
                p.line_segment([pos2(m.x - 3.0, m.y - 1.5), pos2(m.x - 3.0, m.y - 4.0)], stroke);
                p.line_segment([pos2(m.x + 3.0, m.y - 1.5), pos2(m.x + 3.0, m.y - 4.0)], stroke);
                p.line_segment([pos2(m.x - 3.0, m.y - 4.0), pos2(m.x + 3.0, m.y - 4.0)], stroke);
            }
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(title).size(15.0).color(c.text)).wrap());
            ui.add_space(3.0);
            ui.add(egui::Label::new(RichText::new(text).size(13.5).color(c.weak)).wrap());
        });
    });
}

/// A button's width: its text and some air, at least 110 points.
fn button_width(ui: &egui::Ui, label: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), Color32::BLACK);
    (galley.size().x + 40.0).max(110.0)
}

/// A button 40 points high: the app's colour when `filled`, otherwise an outline of that colour.
fn button(ui: &mut egui::Ui, c: &Look, label: &str, filled: bool) -> egui::Response {
    let ink = if filled { c.on_accent } else { c.accent_text };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), ink);
    let (rect, resp) = ui.allocate_exact_size(vec2(button_width(ui, label), 38.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    if filled {
        let toward = if c.on_accent == Color32::WHITE { Color32::BLACK } else { Color32::WHITE };
        let fill = if resp.is_pointer_button_down_on() {
            mix(c.accent, toward, 0.2)
        } else if resp.hovered() {
            mix(c.accent, toward, 0.1)
        } else {
            c.accent
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, c.accent_text), StrokeKind::Inside);
    } else {
        let fill = if resp.is_pointer_button_down_on() {
            c.pill
        } else if resp.hovered() {
            c.accent_soft
        } else {
            c.card
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.5, c.accent_text), StrokeKind::Inside);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.5), 10.0, Stroke::new(2.0, c.accent_text), StrokeKind::Outside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row has all its strings, and no row repeats the English.
    #[test]
    fn every_row_is_complete() {
        for (code, row) in TRANSLATIONS {
            for (s, t) in STRINGS.iter().zip(row) {
                assert!(!t.trim().is_empty(), "{code}: {s}");
                assert_ne!(t, s, "{code} repeats English: {s}");
            }
        }
    }

    /// Whatever the theme's colours, the card's text has 4.5:1 against what it is written on, and
    /// its outlines and drawings 3:1.
    #[test]
    fn the_colours_keep_their_contrast_in_any_theme() {
        let accents = [
            Color32::from_rgb(0x2D, 0x4B, 0xA0),
            Color32::from_rgb(0x8F, 0xA5, 0xE8),
            Color32::from_rgb(0xFF, 0xE0, 0x30),
            Color32::from_rgb(0x80, 0x80, 0x80),
            Color32::WHITE,
            Color32::BLACK,
            Color32::from_rgb(0xA8, 0x35, 0x2A),
            Color32::from_rgb(0x46, 0x6E, 0x28),
        ];
        for visuals in [egui::Visuals::light(), egui::Visuals::dark()] {
            for accent in accents {
                let c = Look::new(&visuals, Some(accent));
                let at = |fg: Color32, bg: Color32, min: f32, what: &str| assert!(ratio(fg, bg) >= min, "{what}: {} on {:?}", ratio(fg, bg), accent);
                at(c.text, c.card, 4.5, "title on card");
                at(c.text, c.header, 4.5, "title on header");
                at(c.weak, c.card, 4.5, "sentences");
                for bg in [c.header, c.pill, c.card, c.accent_soft] {
                    at(c.accent_text, bg, 4.5, "accent text");
                }
                at(c.on_accent, c.accent, 4.5, "Yes label");
                at(c.accent_text, c.card, 3.0, "outline of No");
            }
        }
    }

    /// The card draws in light and dark, and answers nothing until a button is pressed (Esc, Enter and Space right after it appears are not answers: the first focus is on the title).
    #[test]
    fn it_draws_and_waits_for_a_button() {
        for dark in [false, true] {
            let ctx = egui::Context::default();
            ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
            let card = Card {
                lang: "uk",
                app: "Tinta Test",
                accent: Some(Color32::from_rgb(0x2D, 0x4B, 0xA0)),
                title: "T",
                yes: "Y",
                no: "N",
                rights: "R",
                log: true,
            };
            for _ in 0..3 {
                let mut answer = None;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0))),
                    events: [egui::Key::Escape, egui::Key::Enter, egui::Key::Space]
                        .into_iter()
                        .map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE })
                        .collect(),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    answer = ask(ui.ctx(), &card);
                });
                out.textures_delta.clear();
                assert_eq!(answer, None);
            }
        }
    }
}
