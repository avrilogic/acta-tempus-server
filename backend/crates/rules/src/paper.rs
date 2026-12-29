//! How a mail looks (specs/027). One description is written twice, as text and as
//! HTML, so both say the same. The looks are in `paper/paper.html` and
//! `paper/colours.json`; here is only what stands where.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::i18n::{AppLocale, t};

/// A mail as it goes out: a mail program shows the form that it can.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    pub subject: String,
    pub text: String,
    pub html: String,
}

const NAME: &str = "ActaTempus";

/// The page where people choose what comes, and how.
const CHOOSE: &str = "/profile/notifications";

/// One mail.
#[derive(Clone, Debug, Default)]
pub struct Paper {
    pub subject: String,
    /// Stands on the coloured band; empty: the subject does.
    pub title: String,
    /// To type, as large as it gets, instead of a title.
    pub code: String,
    pub blocks: Vec<Block>,
    /// Says why it came.
    pub foot: String,
    /// The foot leads to the page where people choose what comes.
    pub choose: bool,
}

/// One part of a mail, below the band.
#[derive(Clone, Debug)]
pub enum Block {
    Text(String),
    /// Several things in one mail.
    Things(Vec<Thing>),
    /// Its label, and the page it leads to (`/profile`).
    Button(String, String),
    /// What to do if something is wrong.
    Warn(String, String),
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub title: String,
    pub text: String,
    pub at: String,
    /// Its page, or empty.
    pub to: String,
}

impl Paper {
    /// Writes it both ways. `origin` is where the pages are, for example
    /// `https://acta.example.org`; empty: a mail has no links.
    pub fn letter(&self, locale: AppLocale, origin: &str) -> Letter {
        let house = House { locale, origin };
        Letter { subject: self.subject.clone(), text: self.text(&house), html: self.html(&house).0 }
    }

    fn text(&self, house: &House<'_>) -> String {
        let mut parts = Vec::new();
        // A title is the subject already.
        if !self.code.is_empty() {
            parts.push(format!("{}:\n\n    {}", house.say("mail.code"), self.code));
        }
        parts.extend(self.blocks.iter().filter_map(|b| b.text(house)));
        let mut foot = Vec::new();
        if !self.foot.is_empty() {
            foot.push(self.foot.clone());
        }
        if let Some(to) = self.choose_at(house) {
            foot.push(format!("{}: {to}", house.say("mail.choose")));
        }
        foot.extend(house.host().map(str::to_owned));
        if !foot.is_empty() {
            // Mail programs know this line and set apart what follows.
            parts.push(format!("-- \n{}", foot.join("\n")));
        }
        parts.join("\n\n") + "\n"
    }

    fn html(&self, house: &House<'_>) -> Html {
        let title = if self.title.is_empty() { &self.subject } else { &self.title };
        let head = if self.code.is_empty() {
            part("title", &[("title", escape(title))])
        } else {
            part("code", &[("label", escape(&house.say("mail.code"))), ("code", escape(&self.code))])
        };
        // What a mailbox shows beside the subject.
        let first = self.blocks.iter().find_map(|b| match b {
            Block::Text(text) => Some(text.clone()),
            Block::Things(all) => {
                Some(all.iter().map(|thing| thing.title.as_str()).collect::<Vec<_>>().join(", "))
            }
            _ => None,
        });
        let mut foot = Vec::new();
        if !self.foot.is_empty() {
            foot.push(escape(&self.foot).0);
        }
        if let Some(to) = self.choose_at(house) {
            foot.push(link(&to, &house.say("mail.choose")).0);
        }
        foot.extend(house.host().map(|host| escape(host).0));
        let before = |what: &str| part("dark", &[("before", Html(what.into()))]);
        part(
            "page",
            &[
                ("lang", escape(house.locale.as_str())),
                ("subject", escape(&self.subject)),
                ("dark", before("")),
                ("dark_outlook", before("[data-ogsc] ")), // on the web and on phones
                ("preview", escape(&first.unwrap_or_default())),
                ("sign", escape(&NAME[..1])),
                ("house", escape(NAME)),
                ("head", head),
                ("body", self.blocks.iter().map(|b| b.html(house)).collect()),
                ("foot", Html(foot.join("<br>"))),
            ],
        )
    }

    fn choose_at(&self, house: &House<'_>) -> Option<String> {
        house.address(CHOOSE).filter(|_| self.choose)
    }
}

/// Who reads, and where the pages are.
struct House<'a> {
    locale: AppLocale,
    origin: &'a str,
}

impl House<'_> {
    fn say(&self, key: &str) -> String {
        t(self.locale, key, &[])
    }

    /// The address of a page. Only what leads to one gets into a link.
    fn address(&self, to: &str) -> Option<String> {
        let page = !self.origin.is_empty() && to.starts_with('/') && !to.starts_with("//");
        page.then(|| format!("{}{to}", self.origin))
    }

    fn host(&self) -> Option<&str> {
        self.origin.split_once("://").map(|(_, host)| host)
    }
}

/// Both leave out what there is nothing to say of, such as a button where the
/// address of the program is not known.
impl Block {
    fn text(&self, house: &House<'_>) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.trim().to_owned()),
            Self::Things(all) => {
                let row = |thing: &Thing| {
                    let to = house.address(&thing.to).unwrap_or_default();
                    let more: String = [thing.text.as_str(), &thing.at, &to]
                        .into_iter()
                        .filter(|more| !more.is_empty())
                        .map(|more| format!("\n  {}", more.replace('\n', "\n  ")))
                        .collect();
                    format!("- {}{more}", thing.title)
                };
                Some(all.iter().map(row).collect::<Vec<_>>().join("\n\n"))
            }
            Self::Button(label, to) => house.address(to).map(|to| format!("{label}:\n{to}")),
            Self::Warn(lead, text) => Some(format!("{lead} {text}")),
        }
    }

    fn html(&self, house: &House<'_>) -> Html {
        match self {
            Self::Text(text) => part("text", &[("text", lines(text))]),
            Self::Things(all) => {
                let row = |thing: &Thing| {
                    let title = match house.address(&thing.to) {
                        Some(to) => link(&to, &thing.title),
                        None => lines(&thing.title),
                    };
                    let text = lines(&format!("{}\n{}", thing.text, thing.at));
                    part("thing", &[("title", title), ("text", text)])
                };
                part("things", &[("rows", all.iter().map(row).collect())])
            }
            Self::Button(label, to) => match house.address(to) {
                Some(to) => part("button", &[("label", escape(label)), ("address", escape(&to))]),
                None => Html::default(),
            },
            Self::Warn(lead, text) => part("warn", &[("lead", escape(lead)), ("text", lines(text))]),
        }
    }
}

fn link(to: &str, label: &str) -> Html {
    part("to", &[("address", escape(to)), ("label", escape(label))])
}

/// It is finished. Text becomes it by [`escape`], and there is no other way.
#[derive(Clone, Default)]
struct Html(String);

impl FromIterator<Html> for Html {
    fn from_iter<I: IntoIterator<Item = Html>>(all: I) -> Self {
        Self(all.into_iter().map(|html| html.0).collect())
    }
}

fn escape(text: &str) -> Html {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&#34;",
            '\'' => out += "&#39;",
            c => out.push(c),
        }
    }
    Html(out)
}

fn lines(text: &str) -> Html {
    Html(escape(text.trim()).0.replace('\n', "<br>\n"))
}

static SOURCE: LazyLock<String> = LazyLock::new(|| include_str!("paper/paper.html").replace("\r\n", "\n"));

/// The parts of paper.html by name.
static PARTS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let parts = SOURCE.split("<!-- part: ").skip(1).filter_map(|part| part.split_once(" -->\n"));
    parts.map(|(name, body)| (name, body.strip_suffix('\n').unwrap_or(body))).collect()
});

/// The colours by name: `light.card` and so on.
static INK: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    // It is built in, and a test reads it.
    let sides: HashMap<String, HashMap<String, String>> =
        serde_json::from_str(include_str!("paper/colours.json")).unwrap_or_default();
    let named = |(side, colours): (String, HashMap<String, String>)| {
        colours.into_iter().map(move |(name, colour)| (format!("{side}.{name}"), colour))
    };
    sides.into_iter().flat_map(named).collect()
});

/// Fills a part of paper.html. What is filled in is not looked through again.
fn part(name: &str, values: &[(&str, Html)]) -> Html {
    let mut out = String::new();
    let mut rest = PARTS.get(name).copied().unwrap_or_default();
    while let Some((before, (key, after))) =
        rest.split_once("{{").and_then(|(before, rest)| Some((before, rest.split_once("}}")?)))
    {
        out += before;
        let value = values.iter().find(|(name, _)| *name == key).map(|(_, value)| &value.0);
        match value.or_else(|| INK.get(key)) {
            Some(value) => out += value,
            // A test looks for places that nobody fills.
            None => out += &format!("{{{{{key}}}}}"),
        }
        rest = after;
    }
    Html(out + rest + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://acta.example.org";

    fn with(text: &str) -> Paper {
        let t = || text.to_owned();
        Paper {
            subject: "Neues Mitglied".into(),
            foot: "Warum sie kam.".into(),
            choose: true,
            blocks: vec![
                Block::Text(t()),
                Block::Things(vec![
                    Thing { title: t(), text: "Mehr".into(), at: "heute".into(), to: "/time".into() },
                    Thing { title: "Ohne Seite".into(), text: t(), at: t(), to: String::new() },
                ]),
                Block::Button("Öffnen".into(), "/profile".into()),
                Block::Warn("Achtung:".into(), t()),
            ],
            ..Paper::default()
        }
    }

    #[test]
    fn both_forms_say_the_same() {
        let letter = with("Hallo").letter(AppLocale::De, ORIGIN);
        for say in [
            "Hallo",
            "Ohne Seite",
            "https://acta.example.org/time",
            "https://acta.example.org/profile/notifications",
            "Wähle, was kommt und wie",
            "Warum sie kam.",
            "acta.example.org",
        ] {
            assert!(letter.text.contains(say) && letter.html.contains(say), "{say}\n{}", letter.text);
        }
        assert!(letter.html.contains("<html lang=\"de\">"));
        let code = Paper { code: "4821 7390".into(), ..Paper::default() };
        let letter = code.letter(AppLocale::En, ORIGIN);
        assert!(letter.text.starts_with("Your code for ActaTempus:\n\n    4821 7390\n"), "{}", letter.text);
        assert!(
            letter.html.contains(">4821 7390</p>") && letter.html.contains(">Your code for ActaTempus</p>")
        );
    }

    #[test]
    fn nothing_that_somebody_wrote_becomes_markup_or_a_link() {
        let evil = "<img src=x onerror=\"a()\">{{light.card}}'";
        let mut paper = with(evil);
        paper.subject = evil.into();
        paper.blocks.push(Block::Button("Fort".into(), "https://elsewhere.example".into()));
        paper.blocks.push(Block::Button("Fort".into(), "//elsewhere.example".into()));
        let letter = paper.letter(AppLocale::De, ORIGIN);
        assert!(!letter.html.contains("<img") && letter.html.contains("&lt;img src=x onerror=&#34;"));
        assert!(!letter.html.contains("elsewhere") && !letter.text.contains("elsewhere"));
        assert_eq!(letter.html.matches("{{light.card}}").count(), 8, "it is not looked through again");
    }

    #[test]
    fn a_program_without_an_address_writes_no_links() {
        let letter = with("Hallo").letter(AppLocale::De, "");
        assert!(!letter.html.contains("<a ") && !letter.text.contains("://"), "{}", letter.text);
    }

    #[test]
    fn every_place_is_filled() {
        let code = Paper { code: "1".into(), ..Paper::default() };
        for letter in [with("Hallo").letter(AppLocale::De, ORIGIN), code.letter(AppLocale::De, ORIGIN)] {
            assert!(!letter.html.contains("{{"), "{}", letter.html);
        }
    }

    /// WCAG AA, light and dark.
    #[test]
    fn the_colours_can_be_read() {
        let luminance = |colour: &str| {
            let part = |at: usize| {
                let part = f64::from(u8::from_str_radix(&colour[at..at + 2], 16).unwrap()) / 255.0;
                if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
        };
        for side in ["light", "dark"] {
            for (text, grounds) in [
                ("fg", &["card", "page", "warn_bg"][..]),
                ("mute", &["card", "page"]),
                ("link", &["card", "page"]),
                ("band_fg", &["band"]),
                ("band_soft", &["band"]),
                ("button_fg", &["button"]),
                ("warn", &["warn_bg"]),
            ] {
                for ground in grounds {
                    let [a, b] = [text, ground].map(|name| luminance(&INK[&format!("{side}.{name}")]));
                    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(contrast >= 4.5, "{side}: {text} on {ground} is {contrast:.2}");
                }
            }
        }
    }
}
