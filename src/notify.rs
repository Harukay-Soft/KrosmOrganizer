//! Autofocus and auto-accept from the Windows notifications of Dofus Retro,
//! rewritten from Dracoon (Slyss42, MIT, see NOTICE.md).
//!
//! This module holds the rules only: what a notification means, which
//! window it is for, whether an invitation may be accepted. Reading the
//! notifications, focusing and answering are `platform`'s job, behind
//! [`System`]. Nothing here is ever written to disk, and notification
//! texts are never kept.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use arc_swap::ArcSwap;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::platform::WindowId;

/// Past this age the banner, and the pipe that answers it, are gone.
const MAX_ACCEPT_AGE: Duration = Duration::from_secs(10);
const SNORETOAST_VERSION: &str = "0.9.1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Combat,
    PrivateMessage,
    Group,
    Trade,
    Craft,
    Challenge,
    Perceptor,
}

impl Kind {
    /// Display order.
    pub const ALL: [Kind; 7] = [
        Kind::Combat,
        Kind::PrivateMessage,
        Kind::Group,
        Kind::Trade,
        Kind::Craft,
        Kind::Challenge,
        Kind::Perceptor,
    ];
}

/// Body patterns, tried in this order: the first kind that matches wins.
static PATTERNS: LazyLock<Vec<(Kind, Regex)>> = LazyLock::new(|| {
    [
        (Kind::Combat, "de jouer|turn to play|Le toca jugar a"),
        (
            Kind::Trade,
            "te propose de faire un échange|offers a trade|te propone realizar un intercambio",
        ),
        (
            Kind::Group,
            "t['’]invite .+rejoindre son groupe|t['’]invite .+rejoindre sa guilde\
             |You are invited to join .+'s group|invites you to join the .+guild\
             |te invita a unirte a su grupo|te invita a unirte a su gremio",
        ),
        (Kind::PrivateMessage, "^de |^from |^desde "),
        (Kind::Challenge, "te défie|challenges you|te desafía"),
        (
            Kind::Craft,
            "fait appel à tes talents d.artisan|rejoindre son atelier\
             |tous les objets ont été fabriqués|is crying out for your skills\
             |You are invited to join .+'s workshop|All items have been created!\
             |solicita tus talentos de artesano|te invita a pasarte por su taller\
             |¡Todos los objetos han sido fabricados!",
        ),
        (
            Kind::Perceptor,
            "percepteur.+est attaqué en|The perceptor .+is attacked in\
             |El recaudador .+está siendo atacado en",
        ),
    ]
    .into_iter()
    .map(|(kind, src)| {
        let re = RegexBuilder::new(src)
            .case_insensitive(true)
            .build()
            .expect("notification pattern compiles");
        (kind, re)
    })
    .collect()
});

pub fn classify(body: &str) -> Option<Kind> {
    PATTERNS.iter().find(|(_, re)| re.is_match(body)).map(|(k, _)| *k)
}

/// Invitations that may be accepted: French, English and Spanish clients, as
/// (kind, the client's "yes" button, sentence). `{s}` is the sender. The
/// **whole** body has to match, so a private message quoting one of these
/// sentences never does.
#[rustfmt::skip]
const INVITE_SENTENCES: [(Kind, &str, &str); 15] = [
    (Kind::Group, "Oui", r"{s} t['’]invite à rejoindre son groupe\.\s+Acceptes-tu ?\?"),
    (Kind::Group, "Oui", r"{s} t['’]invite à rejoindre sa guilde \(.+\)\.?\s+Acceptes-tu ?\?"),
    (Kind::Craft, "Oui", r"{s} t['’]invite à rejoindre son atelier\.\s+Acceptes-tu ?\?"),
    (Kind::Challenge, "Oui", r"{s} te défie\.\s+Acceptes-tu ?\?"),
    (Kind::Trade, "Oui", r"{s} te propose de faire un échange\.\s+Acceptes-tu ?\?"),
    (Kind::Group, "Yes", r"You are invited to join {s}['’]s group\.\s+Do you accept\?"),
    (Kind::Group, "Yes", r"{s} invites you to join the \(.+\) guild\.\s+What do you say\?"),
    (Kind::Craft, "Yes", r"You are invited to join {s}['’]s workshop\.\s+Do you accept\?"),
    (Kind::Challenge, "Yes", r"{s} challenges you\.\s+Do you accept\?"),
    (Kind::Trade, "Yes", r"{s} offers a trade\.\s+Do you accept\?"),
    (Kind::Group, "Sí", r"{s} te invita a unirte a su grupo\.\s+¿Deseas aceptar\?"),
    (Kind::Group, "Sí", r"{s} te invita a unirte a su gremio \(.+\)\.?\s+¿Deseas aceptar\?"),
    (Kind::Craft, "Sí", r"{s} te invita a pasarte por su taller\.\s+¿Deseas aceptar\?"),
    (Kind::Challenge, "Sí", r"{s} te desafía\.\s+¿Deseas aceptar\?"),
    (Kind::Trade, "Sí", r"{s} te propone realizar un intercambio\.\s+¿Deseas aceptar\?"),
];

static INVITES: LazyLock<Vec<(Kind, &'static str, Regex)>> = LazyLock::new(|| {
    INVITE_SENTENCES
        .iter()
        .map(|&(kind, yes, sentence)| {
            let src = format!("^{}$", sentence.replace("{s}", r"(?P<sender>\S+)"));
            (kind, yes, Regex::new(&src).expect("invite pattern compiles"))
        })
        .collect()
});

fn invite(body: &str) -> Option<(Kind, &'static str, &str)> {
    let text = body.trim();
    INVITES.iter().find_map(|(kind, yes, re)| {
        let sender = re.captures(text)?.name("sender")?;
        Some((*kind, *yes, sender.as_str()))
    })
}

/// The kind and sender of an invitation.
pub fn parse_invite(body: &str) -> Option<(Kind, &str)> {
    invite(body).map(|(kind, _, sender)| (kind, sender))
}

/// Character name without its `-[TAG]` suffix, case folded.
pub fn normalize(name: &str) -> String {
    let name = name.trim();
    let untagged = match name.rfind("-[") {
        Some(at) if name.ends_with(']') && !name[at + 2..name.len() - 1].contains(']') => &name[..at],
        _ => name,
    };
    untagged.to_lowercase()
}

/// What the player chose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Kinds that don't bring a window forward. All of them do by default.
    pub disabled: Vec<Kind>,
    /// Kinds turned off for one character only.
    pub character_off: BTreeMap<String, Vec<Kind>>,
    /// Removes a Dofus notification from Windows once handled.
    pub remove_notification: bool,
    /// Accepts invitations between the player's own characters. Off unless
    /// the player ticks it: it answers the game on their behalf.
    pub auto_accept: bool,
    /// After an accept, goes back to the character who asked.
    pub return_to_sender: bool,
    /// Shows a banner over the client a fight has just brought forward.
    pub turn_banner: bool,
    /// Plays a chime then, with the banner or without.
    pub turn_sound: bool,
    /// In percent of the sound as it was made.
    pub turn_volume: u8,
    /// The chime is the player's own file, kept beside the settings.
    pub turn_own_sound: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            disabled: Vec::new(),
            character_off: BTreeMap::new(),
            remove_notification: true,
            auto_accept: false,
            return_to_sender: false,
            turn_banner: true,
            turn_sound: true,
            turn_volume: 30,
            turn_own_sound: false,
        }
    }
}

impl Prefs {
    /// The volume of the turn's sound, None without one.
    pub fn turn_chime(&self) -> Option<u8> {
        self.turn_sound.then_some(self.turn_volume)
    }

    pub fn is_on(&self, kind: Kind) -> bool {
        !self.disabled.contains(&kind)
    }

    pub fn is_on_for(&self, kind: Kind, character: &str) -> bool {
        self.is_on(kind)
            && !self.character_off.get(character).is_some_and(|off| off.contains(&kind))
    }

    /// Turns a kind on or off for everyone, and forgets the per-character
    /// choices about it.
    pub fn set(&mut self, kind: Kind, on: bool) {
        self.disabled.retain(|&k| k != kind);
        if !on {
            self.disabled.push(kind);
        }
        for off in self.character_off.values_mut() {
            off.retain(|&k| k != kind);
        }
        self.character_off.retain(|_, off| !off.is_empty());
    }

    /// No effect while the kind is off for everyone.
    pub fn set_for(&mut self, kind: Kind, character: &str, on: bool) {
        if !self.is_on(kind) {
            return;
        }
        let off = self.character_off.entry(character.to_string()).or_default();
        off.retain(|&k| k != kind);
        if !on {
            off.push(kind);
        }
        if off.is_empty() {
            self.character_off.remove(character);
        }
    }

    /// Whether the notifications need to be read at all.
    pub fn listening(&self) -> bool {
        self.auto_accept || Kind::ALL.iter().any(|&k| self.is_on(k))
    }
}

/// One Windows notification.
#[derive(Clone, Debug, Default)]
pub struct Toast {
    pub id: u32,
    /// Application that raised it, when Windows tells.
    pub app_id: Option<String>,
    pub title: String,
    pub body: String,
    pub age: Option<Duration>,
}

impl Toast {
    /// From an application that isn't Dofus. An unknown one isn't ruled
    /// out: the body still has to match.
    pub fn is_foreign(&self) -> bool {
        self.app_id.as_ref().is_some_and(|id| !id.to_lowercase().contains("dofus"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    Focused,
    /// Windows didn't let the window come to the front.
    FocusRefused,
    /// No running client has that character.
    NoWindow,
    /// The player turned this kind off.
    TurnedOff,
}

/// What happened to the last Dofus notification, for the settings card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub kind: Kind,
    pub character: String,
    pub outcome: Outcome,
}

/// What the rules need from the system.
pub trait System {
    /// Brings the window forward. False when it didn't come.
    fn focus(&mut self, window: WindowId) -> bool;
    /// Presses "yes" on notification `id`, raised by the client owning
    /// `window`. False when it couldn't be done safely.
    fn accept(&mut self, window: WindowId, id: u32, body: &str) -> bool;
    /// Once the game has brought `recipient` forward, goes back to `sender`.
    fn return_to(&mut self, sender: WindowId, recipient: WindowId);
    /// Tells the player that the character of `window`, now in front, is to
    /// play.
    fn announce_turn(&mut self, window: WindowId, banner: bool, sound: Option<u8>);
}

/// The single window among `accounts` whose character is `name`.
fn window_of(accounts: &[(String, WindowId)], name: &str) -> Option<WindowId> {
    let wanted = normalize(name);
    let mut found = accounts.iter().filter(|(n, _)| normalize(n) == wanted);
    match (found.next(), found.next()) {
        (Some((_, window)), None) => Some(*window),
        _ => None,
    }
}

/// Accepts `toast` if it is a recent invitation from one of the player's
/// own characters to another. Any doubt means no.
fn try_accept(
    prefs: &Prefs,
    toast: &Toast,
    accounts: &[(String, WindowId)],
    recipient: &str,
    system: &mut impl System,
) -> Option<Kind> {
    if !prefs.auto_accept || toast.app_id.is_none() || toast.is_foreign() {
        return None;
    }
    if toast.age.is_some_and(|age| age > MAX_ACCEPT_AGE) {
        return None;
    }
    let (kind, sender) = parse_invite(&toast.body)?;
    let own = accounts.iter().any(|(n, _)| normalize(n) == normalize(sender));
    if !own {
        return None;
    }
    let target = window_of(accounts, recipient)?;
    if !system.accept(target, toast.id, &toast.body) {
        return None;
    }
    if prefs.return_to_sender
        && let Some(from) = window_of(accounts, sender)
        && from != target
    {
        system.return_to(from, target);
    }
    Some(kind)
}

/// Deals with one new notification: accepts it, or brings its character
/// forward. None when it isn't a Dofus notification we understand.
/// `accounts` are the running characters and their windows.
pub fn handle(
    prefs: &Prefs,
    toast: &Toast,
    accounts: &[(String, WindowId)],
    system: &mut impl System,
) -> Option<Report> {
    if toast.is_foreign() {
        return None;
    }
    let character = toast.title.split(" - ").next().unwrap_or_default().trim();
    if character.is_empty() {
        return None;
    }
    let report = |kind, outcome| Some(Report { kind, character: character.to_string(), outcome });
    if let Some(kind) = try_accept(prefs, toast, accounts, character, system) {
        return report(kind, Outcome::Accepted);
    }
    let kind = classify(&toast.body)?;
    let wanted = normalize(character);
    let account = accounts.iter().find(|(n, _)| normalize(n) == wanted);
    let on = match account {
        Some((name, _)) => prefs.is_on_for(kind, name),
        None => prefs.is_on(kind),
    };
    if !on {
        return report(kind, Outcome::TurnedOff);
    }
    match account {
        Some(&(_, window)) if system.focus(window) => {
            if kind == Kind::Combat && (prefs.turn_banner || prefs.turn_sound) {
                system.announce_turn(window, prefs.turn_banner, prefs.turn_chime());
            }
            report(kind, Outcome::Focused)
        }
        Some(_) => report(kind, Outcome::FocusRefused),
        None => report(kind, Outcome::NoWindow),
    }
}

fn is_pipe_of(name: &str, pid: u32) -> bool {
    name.strip_prefix(&format!("dofusretro-notif-{pid}-"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The answer to write, read from the notification's row in the Windows
/// database (`tag`, XML `payload`), if it really is this notification.
fn from_database(tag: &str, payload: &str, pid: u32, body: &str) -> Option<(String, String)> {
    if !is_pipe_of(tag, pid) {
        return None;
    }
    let xml = roxmltree::Document::parse(payload).ok()?;
    let text = xml
        .descendants()
        .find(|n| n.has_tag_name("text") && n.attribute("id") == Some("2"))?;
    if squash(text.text().unwrap_or_default()) != squash(body) {
        return None;
    }
    let (_, yes, _) = invite(body)?;
    xml.descendants()
        .filter(|n| n.has_tag_name("action") && n.attribute("content") == Some(yes))
        .filter_map(|n| n.attribute("arguments"))
        .find(|args| args.starts_with("action=buttonClicked;") && args.contains(tag))
        .map(|args| (tag.to_string(), args.to_string()))
}

/// Which pipe answers the notification of client `pid`, and what to write:
/// the one the database names, or else the only one that client has open.
/// Returns (pipe name, message).
pub fn choose_pipe(
    pipes: &[String],
    row: Option<(&str, &str)>,
    pid: u32,
    body: &str,
) -> Option<(String, String)> {
    if let Some(found) = row.and_then(|(tag, payload)| from_database(tag, payload, pid, body)) {
        // The database is exact: if its pipe is gone, answering another
        // one would answer another invitation.
        return pipes.contains(&found.0).then_some(found);
    }
    let (_, yes, _) = invite(body)?;
    let mut mine = pipes.iter().filter(|p| is_pipe_of(p, pid));
    let (name, None) = (mine.next()?, mine.next()) else {
        return None;
    };
    let message = format!(
        "action=buttonClicked;notificationId={name};pipe=\\\\.\\pipe\\{name};\
         button={yes};version={SNORETOAST_VERSION};"
    );
    Some((name.clone(), message))
}

/// Whether Windows lets KrosmOrganizer read the notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Unknown,
    Allowed,
    Denied,
}

/// Shared between the app and the thread reading the notifications.
#[derive(Default)]
pub struct Shared {
    prefs: ArcSwap<Prefs>,
    /// KrosmOrganizer is activated: nothing is read otherwise.
    active: AtomicBool,
    access: AtomicU8,
    last: Mutex<Option<Report>>,
}

impl Shared {
    pub fn prefs(&self) -> Arc<Prefs> {
        self.prefs.load_full()
    }

    pub fn set_prefs(&self, prefs: Prefs) {
        self.prefs.store(Arc::new(prefs));
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
    }

    pub fn access(&self) -> Access {
        match self.access.load(Ordering::Relaxed) {
            1 => Access::Allowed,
            2 => Access::Denied,
            _ => Access::Unknown,
        }
    }

    pub fn set_access(&self, access: Access) {
        let code = match access {
            Access::Unknown => 0,
            Access::Allowed => 1,
            Access::Denied => 2,
        };
        self.access.store(code, Ordering::Relaxed);
    }

    pub fn last(&self) -> Option<Report> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_last(&self, report: Report) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(report);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        focused: Vec<WindowId>,
        accepted: Vec<WindowId>,
        returned: Vec<(WindowId, WindowId)>,
        announced: Vec<(WindowId, bool, Option<u8>)>,
        refuse_focus: bool,
        refuse_accept: bool,
    }

    impl System for Fake {
        fn focus(&mut self, window: WindowId) -> bool {
            self.focused.push(window);
            !self.refuse_focus
        }
        fn accept(&mut self, window: WindowId, _id: u32, _body: &str) -> bool {
            if !self.refuse_accept {
                self.accepted.push(window);
            }
            !self.refuse_accept
        }
        fn return_to(&mut self, sender: WindowId, recipient: WindowId) {
            self.returned.push((sender, recipient));
        }
        fn announce_turn(&mut self, window: WindowId, banner: bool, sound: Option<u8>) {
            self.announced.push((window, banner, sound));
        }
    }

    fn w(n: i16) -> WindowId {
        WindowId::test(n)
    }

    fn accounts() -> Vec<(String, WindowId)> {
        vec![("Alpha".into(), w(1)), ("Beta-[TAG]".into(), w(2))]
    }

    const TRADE: &str = "Alpha te propose de faire un échange. Acceptes-tu ?";

    fn toast(title: &str, body: &str) -> Toast {
        Toast {
            id: 1,
            app_id: Some("Dofus.Retro".into()),
            title: title.into(),
            body: body.into(),
            age: Some(Duration::from_millis(100)),
        }
    }

    fn accepting() -> Prefs {
        Prefs { auto_accept: true, ..Prefs::default() }
    }

    fn run(prefs: &Prefs, toast: &Toast) -> (Option<Outcome>, Fake) {
        let mut fake = Fake::default();
        let report = handle(prefs, toast, &accounts(), &mut fake);
        (report.map(|r| r.outcome), fake)
    }

    #[test]
    fn every_kind_is_recognised() {
        for (body, kind) in [
            ("C'est à Alpha de jouer !", Kind::Combat),
            ("de Bob : salut", Kind::PrivateMessage),
            ("Bob t'invite à rejoindre son groupe. Acceptes-tu ?", Kind::Group),
            ("Bob t’invite à rejoindre sa guilde (X). Acceptes-tu ?", Kind::Group),
            (TRADE, Kind::Trade),
            ("Bob t'invite à rejoindre son atelier. Acceptes-tu ?", Kind::Craft),
            ("Bob te défie. Acceptes-tu ?", Kind::Challenge),
            ("Ton percepteur X est attaqué en [1,2]", Kind::Perceptor),
        ] {
            assert_eq!(classify(body), Some(kind), "{body}");
        }
        assert_eq!(classify("Mise à jour disponible"), None);
    }

    #[test]
    fn invites_must_match_entirely() {
        assert_eq!(parse_invite(TRADE), Some((Kind::Trade, "Alpha")));
        assert_eq!(parse_invite("de Alpha : Alpha te défie. Acceptes-tu ?"), None);
        assert_eq!(parse_invite("Alpha te défie. Acceptes-tu ? lol"), None);
        assert_eq!(parse_invite("Alpha te défie."), None);
    }

    #[test]
    fn every_invite_is_read_in_the_three_languages() {
        for (kind, yes, sentence) in INVITE_SENTENCES {
            // The sentence as the game words it, built from its pattern.
            let body = sentence
                .replace("{s}", "Mule")
                .replace("['’]", "'")
                .replace(r"\(.+\)\.?", "(Guilde)")
                .replace(r"\(.+\)", "(Guilde)")
                .replace(r"\s+", "\n")
                .replace(" ?\\?", " ?")
                .replace('\\', "");
            assert_eq!(invite(&body), Some((kind, yes, "Mule")), "{body}");
            assert_eq!(classify(&body), Some(kind), "{body}");
            for from in ["de Bob : ", "from Bob: ", "desde Bob: "] {
                assert_eq!(invite(&format!("{from}{body}")), None, "{body}");
            }
        }
    }

    #[test]
    fn the_yes_button_follows_the_language_of_the_invite() {
        let lone = pipes(&["dofusretro-notif-42-1"]);
        for (body, yes) in [
            ("Mule offers a trade. Do you accept?", "button=Yes;"),
            ("Mule te desafía.\n¿Deseas aceptar?", "button=Sí;"),
        ] {
            let (_, message) = choose_pipe(&lone, None, 42, body).unwrap();
            assert!(message.contains(yes), "{message}");
        }
    }

    #[test]
    fn names_ignore_case_and_guild_tag() {
        assert_eq!(normalize("Beta-[TAG]"), "beta");
        assert_eq!(normalize(" BETA "), "beta");
        assert_eq!(normalize("Jean-Paul"), "jean-paul");
    }

    #[test]
    fn brings_the_recipient_forward() {
        let (outcome, fake) = run(&Prefs::default(), &toast("Beta - Dofus Retro", TRADE));
        assert_eq!(outcome, Some(Outcome::Focused));
        assert_eq!(fake.focused, [w(2)]);
        assert!(fake.accepted.is_empty(), "off by default");
    }

    #[test]
    fn accepts_between_own_characters_without_focusing() {
        let (outcome, fake) = run(&accepting(), &toast("Beta - Dofus Retro", TRADE));
        assert_eq!(outcome, Some(Outcome::Accepted));
        assert_eq!(fake.accepted, [w(2)]);
        assert!(fake.focused.is_empty());
        assert!(fake.returned.is_empty());
    }

    #[test]
    fn returns_to_the_sender_when_asked() {
        let prefs = Prefs { return_to_sender: true, ..accepting() };
        let (_, fake) = run(&prefs, &toast("Beta - Dofus Retro", TRADE));
        assert_eq!(fake.returned, [(w(1), w(2))]);
    }

    #[test]
    fn never_accepts_a_stranger_an_old_or_an_unsigned_notification() {
        let stranger = toast("Beta - x", "Zed te propose de faire un échange. Acceptes-tu ?");
        let old = Toast { age: Some(Duration::from_secs(11)), ..toast("Beta - x", TRADE) };
        let unsigned = Toast { app_id: None, ..toast("Beta - x", TRADE) };
        for t in [stranger, old, unsigned] {
            let (outcome, fake) = run(&accepting(), &t);
            assert!(fake.accepted.is_empty());
            assert_eq!(outcome, Some(Outcome::Focused));
        }
    }

    #[test]
    fn a_refused_accept_falls_back_to_focus() {
        let mut fake = Fake { refuse_accept: true, ..Fake::default() };
        let report = handle(&accepting(), &toast("Beta - x", TRADE), &accounts(), &mut fake);
        assert_eq!(report.map(|r| r.outcome), Some(Outcome::Focused));
    }

    #[test]
    fn other_applications_are_ignored() {
        let t = Toast { app_id: Some("Discord".into()), ..toast("Beta - x", TRADE) };
        let (outcome, fake) = run(&accepting(), &t);
        assert_eq!(outcome, None);
        assert!(fake.focused.is_empty() && fake.accepted.is_empty());
    }

    #[test]
    fn turned_off_kinds_do_not_focus() {
        let mut prefs = Prefs::default();
        prefs.set_for(Kind::Trade, "Beta-[TAG]", false);
        let t = toast("Beta - x", TRADE);
        assert_eq!(run(&prefs, &t).0, Some(Outcome::TurnedOff));
        prefs.set(Kind::Trade, false);
        assert!(prefs.character_off.is_empty(), "the global choice wins");
        assert_eq!(run(&prefs, &t).0, Some(Outcome::TurnedOff));
        prefs.set_for(Kind::Trade, "Beta-[TAG]", false);
        assert!(prefs.character_off.is_empty(), "ignored while off for all");
        prefs.set(Kind::Trade, true);
        assert_eq!(run(&prefs, &t).0, Some(Outcome::Focused));
    }

    #[test]
    fn unknown_character_and_refused_focus_are_reported() {
        assert_eq!(
            run(&Prefs::default(), &toast("Zed - x", TRADE)).0,
            Some(Outcome::NoWindow)
        );
        let mut fake = Fake { refuse_focus: true, ..Fake::default() };
        let report = handle(&Prefs::default(), &toast("Beta - x", TRADE), &accounts(), &mut fake);
        assert_eq!(report.map(|r| r.outcome), Some(Outcome::FocusRefused));
    }

    #[test]
    fn a_turn_is_announced_once_its_window_is_in_front() {
        let t = toast("Beta - x", "C'est à Beta de jouer");
        assert_eq!(run(&Prefs::default(), &t).1.announced, [(w(2), true, Some(30))]);
        let silent = Prefs { turn_sound: false, ..Prefs::default() };
        assert_eq!(run(&silent, &t).1.announced, [(w(2), true, None)]);
        // Neither for another kind, nor when unwanted, nor for a window that
        // stayed behind.
        assert!(run(&Prefs::default(), &toast("Beta - x", TRADE)).1.announced.is_empty());
        let unwanted = Prefs { turn_banner: false, turn_sound: false, ..Prefs::default() };
        assert!(run(&unwanted, &t).1.announced.is_empty());
        let mut off = Prefs::default();
        off.set(Kind::Combat, false);
        assert!(run(&off, &t).1.announced.is_empty());
        let mut fake = Fake { refuse_focus: true, ..Fake::default() };
        handle(&Prefs::default(), &t, &accounts(), &mut fake);
        assert!(fake.announced.is_empty());
    }

    #[test]
    fn stops_listening_when_everything_is_off() {
        let mut prefs = Prefs::default();
        for kind in Kind::ALL {
            prefs.set(kind, false);
        }
        assert!(!prefs.listening());
        prefs.auto_accept = true;
        assert!(prefs.listening());
    }

    const TAG: &str = "dofusretro-notif-42-7";
    const ARGS: &str = "action=buttonClicked;notificationId=dofusretro-notif-42-7;button=Oui;";

    fn payload(body: &str) -> String {
        format!(
            r#"<toast><visual><binding template="ToastGeneric"><text id="1">Beta</text><text id="2">{body}</text></binding></visual><actions><action content="Oui" arguments="{ARGS}"/><action content="Non" arguments="action=buttonClicked;{TAG};button=Non;"/></actions></toast>"#
        )
    }

    fn pipes(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn database_row_names_the_exact_pipe() {
        let xml = payload(TRADE);
        let list = pipes(&["dofusretro-notif-42-6", TAG]);
        let got = choose_pipe(&list, Some((TAG, &xml)), 42, TRADE);
        assert_eq!(got, Some((TAG.to_string(), ARGS.to_string())));
        // Its pipe is gone: don't answer another one.
        let other = pipes(&["dofusretro-notif-42-6"]);
        assert_eq!(choose_pipe(&other, Some((TAG, &xml)), 42, TRADE), None);
    }

    #[test]
    fn without_a_usable_row_only_a_lone_pipe_is_answered() {
        let one = pipes(&[TAG, "dofusretro-notif-421-1", "other"]);
        let (name, message) = choose_pipe(&one, None, 42, TRADE).unwrap();
        assert_eq!(name, TAG);
        assert!(message.contains("button=Oui;") && message.contains(r"pipe=\\.\pipe\dofus"));
        let two = pipes(&[TAG, "dofusretro-notif-42-8"]);
        assert_eq!(choose_pipe(&two, None, 42, TRADE), None);
        assert_eq!(choose_pipe(&pipes(&[]), None, 42, TRADE), None);
        // A row about another body counts as no row.
        let xml = payload("autre chose");
        assert_eq!(choose_pipe(&two, Some((TAG, &xml)), 42, TRADE), None);
    }
}
