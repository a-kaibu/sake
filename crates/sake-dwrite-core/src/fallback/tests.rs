use proptest::prelude::*;

use super::{First, Halt, JAPANESE_FALLBACK, Tongue, WESTERN_FALLBACK, Walk, tongue};

/// 地域の名前の、言語の表。どれも Windows 実機で、全ての文字の表のどれと同じかを測った。
#[test]
fn locale_names_choose_the_measured_tables() {
    let of = |name: &str| tongue(&name.encode_utf16().collect::<Vec<_>>());
    assert_eq!(["en-us", "zh", "zh-us", "jav", "en-jp", "x-ja", "fr-fr", ""].map(of), [Tongue::Other; 8]);
    assert_eq!(["ja", "ja-jp", "ja_jp"].map(of), [Tongue::Japanese; 3]);
    assert_eq!(["ko", "ko-kr"].map(of), [Tongue::Korean; 2]);
    assert_eq!(["zh-hans", "zh-hans-hk", "zh-cn", "zh-sg"].map(of), [Tongue::Simplified; 4]);
    assert_eq!(["zh-hant", "zh-tw", "zh-mo", "zh-hk_x"].map(of), [Tongue::Traditional; 4]);
    assert_eq!(["zh-hk", "zh-hk-x"].map(of), [Tongue::HongKong; 2]);
}

/// 二つの機械の表は、全ての文字に組を持ち、組の家族は表の中にある。
#[test]
fn every_character_has_a_group() {
    for machine in [&WESTERN_FALLBACK, &JAPANESE_FALLBACK] {
        for language in &machine.languages {
            for point in 0..=0x10_FFFF {
                let group = language.group(point);
                assert!(group.is_some_and(|(_, group)| group.stand.is_none_or(|stand| stand < machine.stands.len())), "{point:x}");
            }
        }
    }
}

/// 文字列 `text` の `start` からを、一度に `chunk` 単位まで答えて `walk` を終わりまで辿らせ、尋ねられた位置を並べる。
fn asked<T>(text: &[u16], start: usize, chunk: usize, walk: impl Fn(Walk<'_>) -> Result<T, Halt>) -> (Vec<usize>, Option<T>) {
    let (mut answers, mut asked) = (Vec::new(), Vec::new());
    loop {
        let done = match Walk::new(&answers, text.len().strict_sub(start)) {
            Ok(begun) => walk(begun),
            Err(halt) => Err(halt),
        };
        match done {
            Ok(done) => return (asked, Some(done)),
            Err(Halt::Text(at)) => {
                let at = at.strict_add(start);
                asked.push(at);
                answers.push(text[at..].iter().take(chunk).copied().collect());
            }
            Err(Halt::Locale | Halt::Stop(_)) => return (asked, None),
        }
    }
}

/// [`asked`] の、一度に答える単位が 1 と 2 と 3 のとき。
fn thrice(text: &[u16], start: usize, walk: impl Fn(Walk<'_>) -> Result<usize, Halt>) -> [(Vec<usize>, Option<usize>); 3] {
    [1, 2, 3].map(|chunk| asked(text, start, chunk, &walk))
}

/// 渡す側の呼ばれる順は guest/dwfall.golden の chunk と同じ。
#[test]
fn a_source_is_asked_as_windows_asks() {
    let plain = [0x61, 0x62, 0x20, 0x3042, 0x6F22, 0x63];
    let all = |mut walk: Walk<'_>| {
        walk.at(0)?;
        walk.run(First { point: 0x61, width: 1 }, usize::MAX, |_, _| Ok(true))
    };
    for (chunk, places) in [(1, vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]), (2, vec![0, 0, 1, 2, 3, 4, 5]), (3, vec![0, 0, 2, 4, 5]), (6, vec![0])] {
        assert_eq!(asked(&plain, 0, chunk, all), (places, Some(6)));
    }
    let until = |mut walk: Walk<'_>, same: fn(u32, u32) -> bool| {
        let (point, width) = walk.at(0)?.unwrap_or_default();
        let first = First { point, width };
        let to = walk.ahead(|walk| walk.reach(first, usize::MAX, |_, point| same(first.point, point)))?;
        walk.run(first, to, |_, _| Ok(true))
    };
    let twice = |walk: Walk<'_>| until(walk, |first, point| (point < 0x100) == (first < 0x100));
    let doubled = [vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 1, 2, 2, 3], vec![0, 0, 1, 2, 3, 1, 2], vec![0, 0, 2, 2]];
    assert_eq!(thrice(&plain, 0, twice), doubled.map(|places| (places, Some(3))));
    let face = [0x61, 0xD83D, 0xDE00, 0x3042, 0xD83D];
    let pair = |walk: Walk<'_>| until(walk, |first, point| first == 0x1_F600 && point == first);
    assert_eq!(thrice(&face, 1, pair), [vec![1, 1, 2, 2, 3, 3, 4, 2, 3], vec![1, 1, 2, 3, 2], vec![1, 1, 3]].map(|places| (places, Some(2))));
    let lone = [0xD83D, 0xDE00, 0xD83D];
    assert_eq!(asked(&lone, 0, 1, pair), (vec![0, 0, 1, 1, 2, 2, 2, 1, 2], Some(2)));
    assert_eq!(asked(&lone, 0, 2, pair), (vec![0, 0, 1, 2, 1], Some(2)));
    let thai = [0x0E01, 0x0E02];
    assert_eq!(asked(&thai, 0, 1, twice), (vec![0, 0, 1, 1, 1, 1], Some(2)));
    assert_eq!(asked(&[], 0, 1, all), (vec![0], Some(0)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn settling_asks_the_last_unit_at_most_once_more(text in prop::collection::vec(prop_oneof![0x61u16..0x64, 0xD800u16..0xE000], 1..8), chunk in 1usize..5) {
        let read = |walk: &mut Walk<'_>| (0..text.len()).try_for_each(|at| walk.at(at).map(drop));
        let (plain, _) = asked(&text, 0, chunk, |mut walk| read(&mut walk));
        let (settled, done) = asked(&text, 0, chunk, |mut walk| read(&mut walk).and_then(|()| walk.settle()));
        prop_assert!(done.is_some());
        prop_assert!(settled.starts_with(&plain));
        prop_assert!(settled.len() <= plain.len().saturating_add(1));
        prop_assert!(settled.get(plain.len()..).is_some_and(|more| more.iter().all(|at| *at == text.len().saturating_sub(1))));
    }

    #[test]
    fn a_name_that_starts_like_no_language_is_other(name in "[abd-gi-np-uw-y][a-z_-]{0,6}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        let japanese = name == "ja" || name.starts_with("ja-") || name.starts_with("ja_");
        let korean = name == "ko" || name.starts_with("ko-") || name.starts_with("ko_");
        prop_assert_eq!(tongue(&units) == Tongue::Japanese, japanese);
        prop_assert_eq!(tongue(&units) == Tongue::Korean, korean);
    }

    #[test]
    fn a_reach_stays_inside_the_range(text in prop::collection::vec(0x20_u16..0x80, 1..12), until in 0_usize..14) {
        let answers = [text.clone()];
        let Ok(mut walk) = Walk::new(&answers, text.len()) else { return Err(TestCaseError::fail("初めの答え")) };
        let Ok(Some((point, width))) = walk.at(0) else { return Err(TestCaseError::fail("初めの文字")) };
        let Ok(to) = walk.reach(First { point, width }, until, |_, _| true) else { return Err(TestCaseError::fail("辿れない")) };
        prop_assert!(to <= text.len());
        prop_assert!(to <= until.max(1));
    }
}
