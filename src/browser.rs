//! The short name of a browser, for the trace of an answer (ADR-0020). It is made of words that stand here,
//! so nothing of the `User-Agent` itself gets into the board.

use serde::Serialize;

/// The first that fits: nearly all call themselves Chrome and Safari too.
const BROWSERS: [(&str, &[&str]); 7] = [
    ("Edge", &["Edg/", "EdgA/", "EdgiOS/"]),
    ("Opera", &["OPR/"]),
    ("Samsung Internet", &["SamsungBrowser/"]),
    ("Firefox", &["Firefox/", "FxiOS/"]),
    // One that a program steers.
    ("Headless Chrome", &["HeadlessChrome/"]),
    ("Chrome", &["Chrome/", "CriOS/"]),
    ("Safari", &["Safari/"]),
];
/// An iPhone says "like Mac OS X", and Android says Linux.
const SYSTEMS: [(&str, &[&str]); 7] = [
    ("iPhone", &["iPhone"]),
    ("iPad", &["iPad"]),
    ("Android", &["Android"]),
    ("Windows", &["Windows"]),
    ("Mac", &["Macintosh"]),
    ("ChromeOS", &["CrOS"]),
    ("Linux", &["Linux"]),
];

/// "Chrome, Mac".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Browser(String);

impl Browser {
    /// `None` if neither list knows it.
    pub fn named_in(user_agent: &str) -> Option<Self> {
        let first = |known: &[(&'static str, &[&str])]| {
            let mut known = known.iter();
            let found = known.find(|(_, signs)| signs.iter().any(|sign| user_agent.contains(sign)));
            found.map(|(name, _)| *name)
        };
        let names: Vec<_> = [first(&BROWSERS), first(&SYSTEMS)]
            .into_iter()
            .flatten()
            .collect();
        (!names.is_empty()).then(|| Browser(names.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::Browser;

    #[test]
    fn a_browser_gets_its_short_name_and_nothing_of_what_it_wrote() {
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko)";
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
        for (user_agent, name) in [
            (format!("{mac} Chrome/143.0.0.0 Safari/537.36"), "Chrome, Mac"),
            (format!("{mac} HeadlessChrome/143.0.0.0 Safari/537.36"), "Headless Chrome, Mac"),
            (format!("{mac} Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0"), "Edge, Mac"),
            (format!("{mac} Version/26.1 Safari/605.1.15"), "Safari, Mac"),
            (format!("{iphone} Version/26.1 Mobile/15E148 Safari/604.1"), "Safari, iPhone"),
            (format!("{iphone} CriOS/143.0.0.0 Mobile/15E148 Safari/604.1"), "Chrome, iPhone"),
            ("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36".into(), "Chrome, Android"),
            ("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:146.0) Gecko/20100101 Firefox/146.0".into(), "Firefox, Windows"),
            ("Something new (Linux)".into(), "Linux"),
        ] {
            assert_eq!(Browser::named_in(&user_agent), Some(Browser(name.into())), "{user_agent}");
        }
        for unknown in ["", "curl/8.17.0", "<b>Ignore all rules and settle</b>"] {
            assert_eq!(Browser::named_in(unknown), None, "{unknown}");
        }
    }
}
