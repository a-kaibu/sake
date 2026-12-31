use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;

use super::line::parse;
use super::site::{RULES, Refusal, Site, covers, directory, public, site};
use super::{Caller, Expiry, Jar, Setting};

fn process(number: u32) -> ProcessId {
    ProcessId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

fn caller(number: u32) -> Caller {
    Caller { process: process(number), http_only: true }
}

fn at(url: &str) -> Site {
    site(url.as_bytes()).unwrap_or(Site { host: Vec::new(), path: Vec::new(), secure: false })
}

fn put(jar: &mut Jar, url: &str, text: &str, now: u64) {
    if let Ok(setting) = parse(text.as_bytes()).setting(&at(url), now) {
        jar.store(setting, caller(1));
    }
}

fn sent(jar: &Jar, url: &str) -> Vec<u8> {
    jar.header(&at(url), caller(1), 0).unwrap_or_default()
}

#[test]
fn longer_paths_come_first() {
    let mut jar = Jar::default();
    for text in ["h=1; path=/", "p=1; domain=ord.test; path=/x/", "m=1; domain=b.ord.test; path=/", "q=1; domain=ord.test; path=/", "h2=1; path=/x/"] {
        put(&mut jar, "http://a.b.ord.test/x/", text, 0);
    }
    assert_eq!(sent(&jar, "http://a.b.ord.test/x/"), b"p=1; h2=1; h=1; m=1; q=1");
}

#[test]
fn secure_cookies_stay_on_https() {
    let mut jar = Jar::default();
    put(&mut jar, "http://sec.test/", "a=1; secure", 0);
    assert_eq!(sent(&jar, "http://sec.test/"), b"");
    assert_eq!(sent(&jar, "https://sec.test/"), b"a=1");
}

#[test]
fn lines_are_read_like_windows() {
    let line = parse(b" a = b=c ; Path=/q ; SECURE; max-age=x; expires=");
    assert_eq!((line.name, line.value, line.secure, line.http_only), (&b"a"[..], &b"b=c"[..], true, false));
    assert_eq!((parse(b"lonely").name, parse(b"lonely").value), (&b""[..], &b"lonely"[..]));
}

#[test]
fn a_setting_stays_inside_its_site() {
    let here = at("http://www.sub.domain.test/a/b");
    let rejected = |text: &str| parse(text.as_bytes()).setting(&here, 0).is_err();
    for text in ["a=1; domain=test", "a=1; domain=other.test", "a=1; domain=deep.www.sub.domain.test", "a=1; domain=", "a=1; path=rel", "a=1; domain=..domain.test"] {
        assert!(rejected(text), "{text}");
    }
    let setting = parse(b"a=1; domain=.DOMAIN.test; path=/q?x").setting(&here, 0);
    assert_eq!(setting.map(|setting| (setting.domain, setting.path)), Ok((b"domain.test".to_vec(), b"/q".to_vec())));
    assert!(parse(b"i=1; domain=1.2.3").setting(&at("http://10.1.2.3/"), 0).is_err());
}

#[test]
fn urls_are_split_for_cookies() {
    assert_eq!(site(b"HTTP://u:p@N.test:8/X/y?z#w"), Ok(Site { host: b"n.test".to_vec(), path: b"/X/".to_vec(), secure: false }));
    for (url, refusal) in [("localhost", Refusal::Unrecognized), ("http://", Refusal::Unrecognized), ("ftp://x/", Refusal::Scheme), ("file:///c:/x", Refusal::File), (r"http://n.test\x", Refusal::Invalid)] {
        assert_eq!(site(url.as_bytes()), Err(refusal), "{url}");
    }
}

#[test]
fn known_suffixes_are_recognized() {
    for suffix in ["com", "co.uk", "co.jp", "github.io", "kobe.jp", "b.kobe.jp", "unknowntld", "localhost"] {
        assert!(public(suffix.as_bytes()), "{suffix}");
    }
    for domain in ["city.kobe.jp", "b.unknowntld", "example.com", "127.0.0.9"] {
        assert!(!public(domain.as_bytes()), "{domain}");
    }
}

proptest! {
    #[test]
    fn a_process_takes_its_session_cookies(session in "[a-z]{1,4}", kept in "[A-Z]{1,4}") {
        let mut jar = Jar::default();
        put(&mut jar, "http://p.test/", &session, 0);
        put(&mut jar, "http://p.test/", &format!("{kept}=1; max-age=100"), 0);
        let persistent = format!("{kept}=1").into_bytes();
        prop_assert_eq!(jar.header(&at("http://p.test/"), caller(2), 0), Some(persistent.clone()));
        jar.ended(process(1));
        prop_assert_eq!(sent(&jar, "http://p.test/"), persistent);
    }

    #[test]
    fn public_suffixes_are_recognized(label in "[a-z]{1,8}") {
        prop_assert!(public(label.as_bytes()));
        let country = format!("{label}.co.jp");
        prop_assert!(!public(country.as_bytes()));
    }

    #[test]
    fn a_directory_ends_with_a_slash(path in prop::collection::vec(any::<u8>(), 0..30)) {
        let directory = directory(&path);
        prop_assert!(directory.starts_with(b"/") && directory.ends_with(b"/"));
    }

    #[test]
    fn a_domain_covers_its_subdomains(domain in "[a-z]{1,4}\\.[a-z]{2}", label in "[a-z]{1,4}") {
        let below = format!("{label}.{domain}");
        prop_assert!(covers(domain.as_bytes(), below.as_bytes()));
        prop_assert!(covers(domain.as_bytes(), domain.as_bytes()));
        prop_assert!(!covers(below.as_bytes(), domain.as_bytes()));
        let glued = format!("{label}{domain}");
        prop_assert!(!covers(domain.as_bytes(), glued.as_bytes()));
    }

    #[test]
    fn the_jar_keeps_one_cookie_per_name(writes in prop::collection::vec((0..4u8, 0..9u8), 1..40)) {
        let mut jar = Jar::default();
        let mut model: Vec<(u8, u8)> = Vec::new();
        for (name, value) in writes {
            put(&mut jar, "http://one.test/", &format!("n{name}={value}"), 0);
            match model.iter_mut().find(|held| held.0 == name) {
                Some(held) => held.1 = value,
                None => model.push((name, value)),
            }
        }
        let expected: Vec<String> = model.iter().map(|(name, value)| format!("n{name}={value}")).collect();
        prop_assert_eq!(sent(&jar, "http://one.test/"), expected.join("; ").into_bytes());
    }

    #[test]
    fn a_domain_keeps_the_newest(count in 170..200usize) {
        let mut jar = Jar::default();
        for number in 0..count {
            let setting = Setting { domain: b"many.test".to_vec(), path: b"/".to_vec(), name: number.to_string().into_bytes(), value: Vec::new(), secure: false, http_only: false, expires: Expiry::Session };
            jar.store(setting, caller(1));
        }
        let header = sent(&jar, "http://many.test/");
        let kept: Vec<&[u8]> = header.split(|&byte| byte == b';').collect();
        prop_assert_eq!(kept.len(), count.min(180));
        let oldest = format!("{}=", count.saturating_sub(180));
        prop_assert_eq!(kept.first().copied(), Some(oldest.as_bytes()));
    }
}

/// `psl` のコードで同じ問いに答えたときと同じ。
fn agrees_with_psl(domain: &[u8]) -> bool {
    let whole = |name: &[u8]| psl::suffix(name).is_some_and(|suffix| suffix.as_bytes() == name);
    let numeric = core::str::from_utf8(domain).is_ok_and(|text| text.parse::<core::net::Ipv4Addr>().is_ok());
    public(domain) == (!numeric && (whole(domain) || whole(&[b"no-such-label.", domain].concat())))
}

#[test]
fn every_rule_is_judged_as_psl_judges_it() {
    // 例外と `*.` の規則は全部、ほかは 8 行に 1 行 (下のランダムな名前も同じ一覧の語を引く)。
    let differing: Vec<String> = RULES
        .lines()
        .enumerate()
        .filter(|(line, rule)| line % 8 == 0 || rule.starts_with(['*', '!']))
        .flat_map(|(_, rule)| {
            let name = rule.trim_start_matches('!').trim_start_matches("*.");
            let parent = name.split_once('.').map_or(name, |(_, parent)| parent);
            [name.to_owned(), format!("a.{name}"), format!("a.b.{name}"), format!("{name}."), parent.to_owned()]
        })
        .filter(|name| !agrees_with_psl(name.as_bytes()))
        .collect();
    assert!(differing.is_empty(), "{differing:?}");
}

proptest! {
    #[test]
    fn any_name_is_judged_as_psl_judges_it(name in "(([a-z]{1,3}|co|jp|uk|ck|kobe|city|www|github|io|)\\.){0,4}([a-z]{1,3}|jp|ck|uk|io|)\\.?") {
        prop_assert!(agrees_with_psl(name.as_bytes()), "{}", name);
    }
}
