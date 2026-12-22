//! 規則と表を Windows 実機の出力と全ての行で照らす。

use super::rules::{Letter, MarkGroup, Weight, mark_group, same};
use super::{CLASSES_JAPANESE, CLASSES_WESTERN, Found, KINDS, Piece, class, find_exact, find_folded, find_last_folded, pieces_of_bytes, pieces_of_units, weight};
use crate::run::CodePage;

/// 格子の探す側の数 (guest/strgrid.h の `WANTED`)。
const WANTED: usize = 24;

/// guest/strgridw.c の字の組。
const WIDE_SETS: [[u16; 4]; 6] = [
    [0x61, 0x41, 0x62, 0x30BD],
    [0x61, 0xE1, 0xC1, 0xAA],
    [0x6B, 0x212A, 0xAD, 0xFF4B],
    [0xD835, 0xDC00, 0x3042, 0x30A2],
    [0x61, 0x30FC, 0x30FD, 0x3042],
    [0x4E00, 0x3005, 0x309E, 0xFF70],
];
/// guest/strgrid.c の字の組。
const ANSI_SETS: [[u16; 4]; 3] = [[0x61, 0x41, 0x62, 0x83], [0x61, 0xE9, 0xC9, 0x81], [0x61, 0xAD, 0xAA, 0xB0]];
/// 手で選んだ長さ 3 の探す側 (guest/strgrid.h の `THREES`)。
const THREES: [[usize; 3]; 3] = [[0, 0, 2], [2, 1, 0], [3, 0, 1]];

/// 格子の字の書き方を単位の列へ戻す (`digits` は `%` の後ろの桁)。
fn decode(text: &str, digits: usize) -> Vec<u16> {
    let mut units = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
        if c == '%' {
            let (hex, after) = rest.split_at(digits);
            rest = after;
            units.push(u16::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("16 進でない {hex:?}")));
        } else {
            units.push(u16::try_from(u32::from(c)).unwrap_or_else(|_| panic!("単位でない {c:?}")));
        }
    }
    units
}

/// 組 `set` の `index` 番目の探す側 (guest/strgrid.h の `want`)。
fn wanted(set: [u16; 4], index: usize) -> Vec<u16> {
    match index {
        0 => Vec::new(),
        1..=4 => vec![set[index.saturating_sub(1)]],
        5..=20 => vec![set[index.saturating_sub(5) / 4], set[index.saturating_sub(5) % 4]],
        _ => THREES[index.saturating_sub(21)].iter().map(|&symbol| set[symbol]).collect(),
    }
}

/// 格子の一字。
fn cell(found: Found) -> char {
    match found {
        Found::At(at) => char::from_digit(u32::try_from(at).unwrap_or(99), 10).unwrap_or('*'),
        Found::Missing => '-',
        Found::Unmeasured => '?',
    }
}

/// golden `golden` の全ての行を、字に分ける `split` と設定 `locale` の規則と比べ、比べた行の数を返す。
fn compare(golden: &str, sets: &[[u16; 4]], digits: usize, locale: CodePage, split: impl Fn(&[u16]) -> Vec<Piece>) -> usize {
    let mut rows = 0usize;
    for line in golden.lines().filter(|line| line.starts_with('s') && line.contains('=')) {
        let (head, rest) = line.split_once('=').expect("= がある");
        let set = usize::from(head.as_bytes()[1].saturating_sub(b'a'));
        let mut fields = rest.split(' ');
        let text = decode(fields.next().expect("列がある"), digits);
        let pieces = split(&text);
        let needles: Vec<Vec<Piece>> = (0..WANTED).map(|index| split(&wanted(sets[set], index))).collect();
        let mut names = Vec::new();
        for field in fields {
            // 行の終わりの `!0` は、プロセスで初めて字を比べた印 (ゲストの縦断試験が照らす)。
            let field = field.split_once('!').map_or(field, |(cells, _)| cells);
            let (name, cells) = field.split_once(':').unwrap_or_else(|| panic!(": の無い欄 {field:?}"));
            let answers: String = needles
                .iter()
                .map(|needle| {
                    cell(match name {
                        "ss" => find_exact(&pieces, needle),
                        "si" => find_folded(&pieces, needle, locale),
                        "rN" => find_last_folded(&pieces, None, needle, locale),
                        _ => find_last_folded(&pieces, Some(name[1..].parse().expect("終わりの位置")), needle, locale),
                    })
                })
                .collect();
            assert_eq!(answers, cells, "{head} {text:04x?} {name}");
            names.push(name.to_owned());
        }
        let ends = (0..=text.len()).map(|end| format!("r{end}"));
        let all: Vec<String> = ["ss", "si", "rN"].map(str::to_owned).into_iter().chain(ends).collect();
        assert_eq!(names, all, "{head} の欄");
        rows = rows.saturating_add(1);
    }
    rows
}

/// バイトの列を `code_page` の字に分ける。
fn bytes(code_page: CodePage) -> impl Fn(&[u16]) -> Vec<Piece> {
    move |units| {
        let bytes: Vec<u8> = units.iter().map(|&unit| u8::try_from(unit).expect("バイト")).collect();
        pieces_of_bytes(&bytes, code_page).expect("格子に分けられない列は無い")
    }
}

#[test]
fn the_rules_match_the_windows_grids() {
    let wide = include_str!("../../../../../../guest/strgridw.golden");
    assert_eq!(compare(wide, &WIDE_SETS, 4, CodePage::Western, pieces_of_units), 341 * 6);
    let western = include_str!("../../../../../../guest/strgrid.golden");
    assert_eq!(compare(western, &ANSI_SETS, 2, CodePage::Western, bytes(CodePage::Western)), 341 * 3);
    let japanese = include_str!("../../../../../../guest/strgrid.ja-golden");
    assert_eq!(compare(japanese, &ANSI_SETS, 2, CodePage::Japanese, bytes(CodePage::Japanese)), 341 * 3);
}

/// 仲間の出力 `text` の、`unit` の仲間 (無い単位は自分)。
fn measured_classes(text: &str) -> Vec<u16> {
    let hex = |digits: &str| u16::from_str_radix(digits, 16).expect("16 進");
    let mut map: Vec<u16> = (0..=u16::MAX).collect();
    for line in text.lines().filter(|line| *line != "class") {
        let (from, to, sign, value) = (hex(&line[0..4]), hex(&line[5..9]), &line[10..11], hex(&line[11..15]));
        for unit in from..=to {
            map[usize::from(unit)] = if sign == "+" { value.saturating_add(unit.saturating_sub(from)) } else { value };
        }
    }
    map
}

#[test]
fn the_tables_hold_the_measured_classes() {
    let western = [
        include_str!("../../../../../../guest/strfold0.golden"),
        include_str!("../../../../../../guest/strfold1.golden"),
        include_str!("../../../../../../guest/strfold2.golden"),
        include_str!("../../../../../../guest/strfold3.golden"),
        include_str!("../../../../../../guest/strfold4.golden"),
        include_str!("../../../../../../guest/strfold5.golden"),
        include_str!("../../../../../../guest/strfold6.golden"),
        include_str!("../../../../../../guest/strfold7.golden"),
    ]
    .concat();
    let japanese = include_str!("../../../../../../guest/strfoldja.txt");
    for (locale, text) in [(CodePage::Western, western.as_str()), (CodePage::Japanese, japanese)] {
        for (unit, expected) in (0..=u16::MAX).zip(measured_classes(text)) {
            assert_eq!(class(locale, unit), expected, "{locale:?} {unit:04x}");
        }
    }
    for runs in [&CLASSES_WESTERN[..], &CLASSES_JAPANESE[..]] {
        assert!(runs.windows(2).all(|pair| pair[0].to < pair[1].from), "続きが単位の順でない");
    }
    assert!(KINDS.windows(2).all(|pair| pair[0].to < pair[1].from), "働きが単位の順でない");
    let hex = |digits: &str| u16::from_str_radix(digits, 16).expect("16 進");
    let mut expected = vec!['p'; 0x1_0000];
    for line in include_str!("../../../../../../guest/strkind.golden").lines().skip(1).take_while(|line| !line.starts_with("plain")) {
        for unit in hex(&line[0..4])..=hex(&line[5..9]) {
            expected[usize::from(unit)] = line.chars().last().expect("印");
        }
    }
    for (unit, kind) in (0..=u16::MAX).zip(expected) {
        let own = match weight(unit) {
            Weight::Plain => 'p',
            Weight::Ignored => 'i',
            Weight::Mark(MarkGroup::Long | MarkGroup::HalfLong | MarkGroup::Repeat | MarkGroup::Voiced | MarkGroup::Ditto | MarkGroup::Double | MarkGroup::Yi) => 'r',
            Weight::Loose => 'x',
        };
        assert_eq!(own, kind, "{unit:04x}");
        assert_eq!(own == 'r', mark_group(unit).is_some(), "{unit:04x}");
    }
}

/// 印は、測った全ての前の字の後ろで、規則の決める字とだけ同じになる。前の字がかな・ASCII の英数字と空白・漢字・記号なら、答えは
/// 必ず決まる。
#[test]
fn marks_follow_the_measured_previous_letters() {
    let letter = |unit: u16| Letter { unit, class: class(CodePage::Western, unit), weight: weight(unit) };
    let unit = |digits: &str| u16::from_str_radix(digits, 16).expect("16 進");
    let golden = include_str!("../../../../../../guest/strmark.golden");
    let mut candidates: Vec<u16> = (0x3041..=0x3096).chain(0x30A1..=0x30FA).chain(0xFF66..=0xFF9D).chain(0x30..=0x39).chain(0x61..=0x7A).collect();
    candidates.extend((0x2015..=0xFF70).filter(|&at| mark_group(at).is_some()));
    let mut decided = 0;
    let lines = golden.lines();
    for line in lines.filter(|line| !line.starts_with("after different")) {
        let (head, hits) = line.split_once('=').expect("= がある");
        let (previous, marks) = head.split_once(' ').expect("空白がある");
        let previous = unit(previous);
        let hits: Vec<u16> = hits.split(',').filter(|hit| !hit.is_empty()).map(unit).collect();
        let measured = matches!(previous, 0x20..=0x7E | 0x3001 | 0x3041..=0x30FB | 0x4E00..=0x9FFF | 0xFF66..=0xFF9D);
        for mark in marks.split(',').map(unit) {
            for &candidate in candidates.iter().chain([&previous]) {
                let Some(answer) = same(Some(letter(previous)), letter(mark), letter(candidate)) else {
                    assert!(!measured, "{previous:04x} の後の {mark:04x} と {candidate:04x} が決まらない");
                    continue;
                };
                assert_eq!(answer, hits.contains(&candidate), "{previous:04x} の後の {mark:04x} と {candidate:04x}");
                decided = usize::saturating_add(decided, 1);
            }
        }
    }
    assert!(decided > 200_000, "照らした組が {decided} しか無い");
}
