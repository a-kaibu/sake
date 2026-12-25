//! 規則を Windows 実機の格子 (guest/pathgrid.h の出力) と全ての行で照らす。
//!
//! 格子の各行の文字列を読み、ゲストと同じ形 (返り値と、'x' で埋めた 300 単位のバッファの書き換え) に規則の答えを書いて、
//! 行の全ての欄と比べる。

use super::{Buffer, Form};
use crate::run::CodePage;

/// ゲストのバッファの単位の数。
const SIZE: usize = 300;
/// ゲストがバッファを埋める単位 ('x')。
const FILL: u16 = 0x78;
/// `.t` (PathAddExtension・PathRenameExtension に渡す拡張子)。
const DOT_T: [u16; 2] = [0x2E, 0x74];
/// PathAddExtension の NULL の拡張子が意味する `.exe`。
const DOT_EXE: [u16; 4] = [0x2E, 0x65, 0x78, 0x65];

/// 形 `form` の `L` の単位 (A は 932 の先頭のバイト 0x83、W は U+30BD)。
fn lead(form: Form) -> u16 {
    match form {
        Form::Wide => 0x30BD,
        Form::Ansi(_) => 0x83,
    }
}

/// ゲストの書き方 (guest/pathgrid.h の put_unit) で単位を書く。
fn encode(form: Form, unit: u16, out: &mut String) {
    match unit {
        0 => out.push('~'),
        0x20 => out.push('_'),
        _ if unit == lead(form) => out.push('L'),
        0x21..=0x7E if !matches!(unit, 0x5F | 0x7E | 0x25 | 0x4C) => out.push(char::from(unit.to_le_bytes()[0])),
        _ => match form {
            Form::Wide => out.push_str(&format!("%{unit:04x}")),
            Form::Ansi(_) => out.push_str(&format!("%{unit:02x}")),
        },
    }
}

/// ゲストの書き方の文字列を単位の列へ戻す。
fn decode(form: Form, text: &str) -> Vec<u16> {
    let digits = match form {
        Form::Wide => 4,
        Form::Ansi(_) => 2,
    };
    let mut units = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
        let unit = match c {
            '~' => 0,
            '_' => 0x20,
            'L' => lead(form),
            '%' => {
                let hex = rest.get(..digits).unwrap_or_default();
                rest = rest.get(digits..).unwrap_or_default();
                u16::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("16 進でない {hex:?} ({text:?})"))
            }
            _ => {
                let Ok(unit) = u16::try_from(u32::from(c)) else { panic!("単位でない {c:?}") };
                unit
            }
        };
        units.push(unit);
    }
    units
}

/// ゲストの put_buffer: 変わらなければ `=`、変われば長さ + 2 単位まで。
fn render(form: Form, text: &[u16], buffer: &Buffer) -> String {
    let mut was = text.to_vec();
    was.push(0);
    let full = |units: &[u16]| -> Vec<u16> {
        let mut grown = units.to_vec();
        grown.resize(SIZE.max(grown.len()), FILL);
        grown
    };
    let now = full(buffer.units());
    if now == full(&was) {
        return "=".to_owned();
    }
    let mut out = String::new();
    for &unit in now.iter().take(text.len().saturating_add(2).min(SIZE)) {
        encode(form, unit, &mut out);
    }
    out
}

/// ゲストの put_place (`None` は N)。
fn place(at: Option<usize>) -> String {
    at.map_or_else(|| "N".to_owned(), |n| n.to_string())
}

/// 文字列 `text` の一行の欄 (名前と値) を規則から作る。
fn row(form: Form, text: &[u16]) -> Vec<(&'static str, String)> {
    let fresh = || Buffer::new(text);
    let flag = |b: bool| u8::from(b).to_string();
    let mut fields = Vec::new();
    let mut b = fresh();
    let r = super::remove_file_spec(form, text, &mut b);
    fields.push(("rfs", format!("{},{}", flag(r), render(form, text, &b))));
    fields.push(("ffn", super::find_file_name(form, text).to_string()));
    fields.push(("fe", super::find_extension(form, text).to_string()));
    let mut b = fresh();
    let p = super::remove_backslash(form, text, &mut b);
    fields.push(("rb", format!("{p},{}", render(form, text, &b))));
    let mut b = fresh();
    let p = super::add_backslash(form, text, &mut b);
    fields.push(("ab", format!("{},{}", place(p), render(form, text, &b))));
    let mut b = fresh();
    super::strip_path(form, text, &mut b);
    fields.push(("sp", render(form, text, &b)));
    fields.push(("ir", flag(super::is_relative(text))));
    fields.push(("iu", flag(super::is_unc(form, text))));
    fields.push(("irt", flag(super::is_root(form, text))));
    let mut b = fresh();
    let r = super::strip_to_root(form, text, &mut b);
    fields.push(("str", format!("{},{}", flag(r), render(form, text, &b))));
    fields.push(("sr", place(super::skip_root(form, text))));
    fields.push(("fnc", place(super::find_next_component(form, text))));
    fields.push(("dn", super::drive_number(form, text).to_string()));
    let mut b = fresh();
    super::remove_extension(form, text, &mut b);
    fields.push(("rx", render(form, text, &b)));
    let mut b = fresh();
    let r = super::unquote_spaces(text, &mut b);
    fields.push(("uq", format!("{},{}", flag(r), render(form, text, &b))));
    let mut b = fresh();
    super::remove_blanks(text, &mut b);
    fields.push(("rbl", render(form, text, &b)));
    fields.push(("ifs", flag(super::is_file_spec(form, text))));
    let mut b = fresh();
    super::remove_args(form, text, &mut b);
    fields.push(("ra", render(form, text, &b)));
    fields.push(("ga", super::get_args(form, text).to_string()));
    fields.push(("ius", flag(super::is_unc_server(form, text))));
    fields.push(("iuss", flag(super::is_unc_server_share(form, text))));
    let mut b = fresh();
    let r = super::quote_spaces(form, text, &mut b);
    fields.push(("qs", format!("{},{}", flag(r), render(form, text, &b))));
    let mut b = fresh();
    let r = super::add_extension(form, text, &DOT_EXE, &mut b);
    fields.push(("ae", format!("{},{}", flag(r), render(form, text, &b))));
    let mut b = fresh();
    let r = super::add_extension(form, text, &DOT_T, &mut b);
    fields.push(("aet", format!("{},{}", flag(r), render(form, text, &b))));
    let mut b = fresh();
    let r = super::rename_extension(form, text, &DOT_T, &mut b);
    fields.push(("re", format!("{},{}", flag(r), render(form, text, &b))));
    fields
}

/// 格子 `golden` の全ての行を規則と比べ、違う欄を返す。最後のエラーの印 (`!`) は格子の中に無いことも確かめる。
fn mismatches(form: Form, golden: &[u8]) -> (usize, Vec<String>) {
    let text: String = golden.iter().map(|&b| char::from(b)).collect();
    let mut rows = 0usize;
    let mut bad = Vec::new();
    for line in text.split("\r\n") {
        if !(line.starts_with('p') && line.get(1..2).is_some_and(|d| d.chars().all(|c| c.is_ascii_digit()))) {
            continue;
        }
        rows = rows.saturating_add(1);
        let mut parts = line.split(' ');
        let head = parts.next().unwrap_or_default();
        let input = decode(form, head.split_once('=').map_or("", |(_, s)| s));
        let want: Vec<(&str, &str)> = parts.filter_map(|part| part.split_once(':')).collect();
        let got = row(form, &input);
        assert_eq!(want.len(), got.len(), "欄の数: {line}");
        for ((wk, wv), (gk, gv)) in want.iter().zip(&got) {
            assert_eq!(wk, gk, "欄の名前: {line}");
            if wv != gv {
                bad.push(format!("{head} {wk}: Windows {wv} 規則 {gv}"));
            }
        }
    }
    (rows, bad)
}

#[test]
fn the_rules_match_the_windows_grids() {
    let grids: [(Form, &[u8]); 3] = [
        (Form::Ansi(CodePage::Western), include_bytes!("../../../../../../../guest/pathgrid.golden")),
        (Form::Wide, include_bytes!("../../../../../../../guest/pathgridw.golden")),
        (Form::Ansi(CodePage::Japanese), include_bytes!("../../../../../../../guest/pathgrid.ja-golden")),
    ];
    let mut report = Vec::new();
    for (form, golden) in grids {
        let (rows, bad) = mismatches(form, golden);
        assert!(rows > 1555, "{form:?}: 格子の行が {rows}");
        if !bad.is_empty() {
            report.push(format!("{form:?}: {} 欄が違う\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}

/// 格子の字の書き方は一対一 (ASCII の `L` と先頭の字の印、`%` の 16 進が紛れない): 全ての単位を書いて戻すと同じ単位。
#[test]
fn the_guest_spelling_is_one_to_one() {
    for form in [Form::Wide, Form::Ansi(CodePage::Japanese)] {
        let last = match form {
            Form::Wide => u16::MAX,
            Form::Ansi(_) => 0xFF,
        };
        for unit in 0..=last {
            let mut text = String::new();
            encode(form, unit, &mut text);
            assert_eq!(decode(form, &text), vec![unit], "{unit:#x} を {text:?} と書くと戻らない");
        }
    }
}
