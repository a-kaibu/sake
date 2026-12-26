//! URL の規則の性質。部品から組み立てた URL の部分と、書いた file の URL を読み戻した名前を、元の部品と比べる。

use super::{Applied, Part, Refusal, applied, applied_text, file_url, fragment, is_drive, kind_of, part, part_text, scheme_end};
use proptest::prelude::{ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// UTF-16 の列。
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 部分の範囲の字 (無ければ理由)。
fn taken(url: &[u16], wanted: Part) -> Result<Vec<u16>, Refusal> {
    part(url, wanted).map(|span| span.of(url).to_vec())
}

/// 区切りの意味を持つ字と、持たない字の混ざる列。
fn mixed() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![
        prop::sample::select(units(":/\\?#@.|[]%+- aZ09htmfilewww")),
        prop::sample::select(vec![0x08u16, 0x09, 0x0A, 0x0D, 0x1F, 0x7F, 0xC0, 0xD7, 0xFF, 0x100, 0x3042, 0xD800]),
        any::<u16>(),
    ];
    prop_oneof![
        prop::collection::vec(unit.clone(), 0..24),
        (prop::sample::select(vec!["http:", "HTTPS://", "file:", "file://", "mailto:", "ab:", "a:", "c:", "\\\\", "www", "ftp"]), prop::collection::vec(unit, 0..16))
            .prop_map(|(head, tail)| units(head).into_iter().chain(tail).collect()),
    ]
}

/// ドライブのパスの、印にも除く印にもならない字の名前。
fn name() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![prop::sample::select(units("abcXYZ019 %&[]{}^`\"<>;=,!'()+-_~\\")), 0x7Fu16..0x100, 0x3040u16..0x3100];
    prop::collection::vec(unit, 0..20)
}

/// `%XX` を単位に戻し、`/` を `\` にする。
fn read_back(written: &[u16]) -> Vec<u16> {
    let mut name = Vec::new();
    let mut rest = written.iter().copied();
    while let Some(unit) = rest.next() {
        if unit == u16::from(b'%') {
            let digit = |unit: Option<u16>| unit.and_then(|unit| char::from_u32(unit.into())).and_then(|digit| digit.to_digit(16));
            let (high, low) = (digit(rest.next()), digit(rest.next()));
            name.push(high.zip(low).and_then(|(high, low)| high.checked_mul(16).and_then(|high| high.checked_add(low)).and_then(|unit| u16::try_from(unit).ok())).unwrap_or(u16::MAX));
        } else if unit == u16::from(b'/') {
            name.push(u16::from(b'\\'));
        } else {
            name.push(unit);
        }
    }
    name
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_parts_of_a_built_url_are_its_pieces(
        scheme in prop::sample::select(vec!["http", "Ftp", "HTTPS", "nntp", "telnet"]),
        user in prop::option::of("[a-z0-9]{0,4}"),
        word in prop::option::of("[a-z0-9:]{0,4}"),
        host in "[a-z0-9.]{0,6}",
        port in prop::option::of("[0-9]{0,4}"),
        path in "(/[a-z.@:]{0,5}){0,3}",
        query in prop::option::of("[a-z=&/?@:]{0,5}"),
        sharp in prop::option::of("[a-z?/]{0,4}"),
    ) {
        let word = user.as_ref().and(word);
        let mut url = format!("{scheme}://");
        if let Some(user) = &user {
            url += user;
            if let Some(word) = &word { url += &format!(":{word}"); }
            url += "@";
        }
        url += &host;
        if let Some(port) = &port { url += &format!(":{port}"); }
        url += &path;
        if let Some(query) = &query { url += &format!("?{query}"); }
        if let Some(sharp) = &sharp { url += &format!("#{sharp}"); }
        let url = units(&url);
        // 宛先の部分は、頼めばスキームを前に付ける。スキームはいつも小文字。
        for (wanted, text) in [(Part::Host, Some(host.as_str())), (Part::User, user.as_deref()), (Part::Password, word.as_deref()), (Part::Port, port.as_deref())] {
            prop_assert_eq!(part_text(&url, wanted, false), text.map(units).ok_or(Refusal::Absent));
            prop_assert_eq!(part_text(&url, wanted, true), text.map(|text| units(&format!("{}:{text}", scheme.to_ascii_lowercase()))).ok_or(Refusal::Absent));
        }
        prop_assert_eq!(part_text(&url, Part::Scheme, true), Ok(units(&scheme.to_ascii_lowercase())));
        prop_assert_eq!(part_text(&url, Part::Query, true), taken(&url, Part::Query));
        prop_assert_eq!(taken(&url, Part::Scheme), Ok(units(scheme)));
        prop_assert_eq!(taken(&url, Part::Host), Ok(units(&host)));
        prop_assert_eq!(taken(&url, Part::User), user.as_deref().map(units).ok_or(Refusal::Absent));
        prop_assert_eq!(taken(&url, Part::Password), word.as_deref().map(units).ok_or(Refusal::Absent));
        prop_assert_eq!(taken(&url, Part::Port), port.as_deref().map(units).ok_or(Refusal::Absent));
        // `#` の後ろの `?` は、前に `?` が無ければ問い合わせを始め、列の終わりまで続く。
        let asked = query.or_else(|| sharp.as_ref().and_then(|sharp| sharp.split_once('?')).map(|(_, rest)| rest.to_owned()));
        prop_assert_eq!(taken(&url, Part::Query), Ok(units(&asked.unwrap_or_default())));
    }

    #[test]
    fn every_url_gives_spans_inside_itself(url in mixed(), flags in prop_oneof![0u32..16, any::<u32>()]) {
        for wanted in [Part::Scheme, Part::Host, Part::User, Part::Password, Part::Port, Part::Query] {
            if let Ok(span) = part(&url, wanted) {
                prop_assert!(span.from <= span.to && span.to <= url.len());
            }
        }
        match applied(&url, flags) {
            Applied::Kept => {}
            Applied::Prefixed { skip, .. } | Applied::File { skip } => prop_assert!(skip <= url.len()),
        }
        if scheme_end(&url).is_some() && flags & 8 == 0 {
            prop_assert_eq!(applied(&url, flags), Applied::Kept);
        }
        prop_assert!(fragment(&url) <= url.len());
    }

    /// スキームの無い宛先に付くスキームは、宛先の初めの名前か、既定か、file。付いた列にはもう付かない。
    #[test]
    fn a_scheme_is_put_before_a_bare_address(host in "[a-z]{3,6}[.][a-z]{2,3}", web in prop::sample::select(vec![("www.", "http://"), ("ftp.", "ftp://"), ("home.", "http://"), ("mosaic.", "http://")]), letter in "[A-Z]", scheme: bool) {
        let (head, applied) = web;
        let address = format!("{head}{host}");
        let guessed = applied_text(&units(&address), 2);
        prop_assert_eq!(guessed.clone(), Some(units(&format!("{applied}{address}"))));
        prop_assert_eq!(guessed.and_then(|text| applied_text(&text, 2)), None);
        for bare in [address.clone(), format!("//{address}")] {
            prop_assert_eq!(applied_text(&units(&bare), 1), Some(units(&format!("http://{address}"))));
        }
        let file = format!("{letter}:\\{host}");
        prop_assert_eq!(applied_text(&units(&file), 4), Some(units(&format!("file:///{letter}:/{host}"))));
        if scheme {
            prop_assert_eq!(applied_text(&units(&format!("http://{address}")), 7), None);
        }
    }

    #[test]
    fn a_written_file_name_reads_back(rest in name(), last in prop::sample::select(units("azAZ09%")), tail in prop::collection::vec(prop::sample::select(vec![0x20u16, 0x01, 0x1F, 0x09]), 0..4)) {
        let path: Vec<u16> = units("C:\\").into_iter().chain(rest).chain([last]).collect();
        let url = file_url(&path);
        let head = units("file:///");
        prop_assert!(url.starts_with(&head));
        let written = url.get(head.len()..).unwrap_or_default();
        prop_assert!(written.iter().all(|&unit| unit > 0x20 && unit != u16::from(b'\\') && !(0x7F..0x100).contains(&unit)));
        prop_assert_eq!(read_back(written), path.clone());
        // 終わりの空白以下の字は書かない。
        let padded: Vec<u16> = path.into_iter().chain(tail).collect();
        prop_assert_eq!(file_url(&padded), url);
    }

    #[test]
    fn scheme_names_ignore_case(scheme in "[a-zA-Z+.-]{0,12}") {
        prop_assert_eq!(kind_of(&units(&scheme)), kind_of(&units(&scheme.to_ascii_uppercase())));
    }
}

#[test]
fn a_scheme_needs_two_characters() {
    assert_eq!((scheme_end(&units("a:x")), scheme_end(&units("ab:x"))), (None, Some(2)));
}

#[test]
fn a_bar_makes_a_drive_of_anything_but_a_separator() {
    assert_eq!(["c|", "1|", "/|", "\\|"].map(|text| is_drive(&units(text), 0)), [true, true, false, false]);
}

#[test]
fn only_a_file_scheme_is_skipped_when_guessing_a_file() {
    assert_eq!(applied(&units("file://c:x"), 8 | 4), Applied::File { skip: 7 });
    assert_eq!(applied(&units("fil://c:x"), 8 | 4), Applied::Kept);
}
