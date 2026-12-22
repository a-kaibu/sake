//! URL の規則の、任意の列についての性質。Windows 実機の全ての行との照合は tests.rs。

use super::rules::{self, Applied, Kind, Part, Refusal, Spelled, applied, authority, fragment, in_scheme, is_drive_letter, scheme_end, spelled, starts_with};
use super::{E_INVALIDARG, E_UNEXPECTED, fitted, part_of};

/// 任意の部分。
fn any_part() -> Part {
    match kani::any::<u8>() % 6 {
        0 => Part::Scheme,
        1 => Part::Host,
        2 => Part::User,
        3 => Part::Password,
        4 => Part::Port,
        _ => Part::Query,
    }
}

/// どの単位も、書き方は三つのどれか一つに決まり、書いた字はパスの区切りの `\` にも空白にもならない。
#[kani::proof]
#[kani::unwind(1)]
fn url_units() {
    let unit: u16 = kani::any();
    assert!(!(in_scheme(unit) && unit >= 0x80));
    assert!(rules::is_slash(unit) == (unit == 0x2F || unit == 0x5C));
    assert!(!is_drive_letter(unit) || (unit >= 0x41 && unit <= 0xFF && unit != 0xD7 && unit != 0xF7));
    match spelled(unit) {
        Spelled::Dropped => assert!(unit == 9 || unit == 10 || unit == 13),
        Spelled::Plain(plain) => assert!(plain != 0x5C && plain > 0x20 && (plain == unit || (unit == 0x5C && plain == 0x2F))),
        Spelled::Percent(byte) => {
            assert!(u16::from(byte) == unit);
            let [mark, high, low] = rules::percent(byte);
            let value = |digit: u16| if digit <= 0x39 { digit - 0x30 } else { digit - 0x41 + 10 };
            assert!(mark == 0x25 && value(high) * 16 + value(low) == unit);
        }
    }
}

/// スキームの終わりは `:` で、前の 2 字以上は全てスキームの字。
#[kani::proof]
#[kani::unwind(6)]
fn url_scheme_ends() {
    let url: [u16; 5] = kani::any();
    if let Some(end) = scheme_end(&url) {
        assert!(end >= 2 && end < url.len() && url[end] == 0x3A);
        let at: usize = kani::any();
        kani::assume(at < end);
        assert!(in_scheme(url[at]));
    }
}

/// 任意の三字が続く `//` の、どの種類のどの部分の範囲も列の中にあり、`/`・`\`・`?` を含まない。
#[kani::proof]
#[kani::unwind(6)]
fn url_part_spans() {
    let [a, b, c] = kani::any::<[u16; 3]>();
    let url = [0x2F, 0x2F, a, b, c];
    let kind = match kani::any::<u8>() % 4 {
        0 => Kind::File,
        1 => Kind::Hosted,
        2 => Kind::Opaque,
        _ => Kind::Other,
    };
    let answer = authority(&url, 0, kind, any_part());
    assert!(kind == Kind::File || kind == Kind::Hosted || answer == Err(Refusal::Fail));
    if let Ok(span) = answer {
        assert!(span.from <= span.to && span.to <= url.len());
        let at: usize = kani::any();
        if span.from <= at && at < span.to {
            assert!(url[at] != 0x2F && url[at] != 0x5C && url[at] != 0x3F && (kind == Kind::File || url[at] != 0x23));
        }
    }
}

/// 列の始まりの比べ方は ASCII の大小だけを見る。
#[kani::proof]
#[kani::unwind(5)]
fn url_words() {
    let text: [u16; 3] = kani::any();
    let same = |unit: u16, lower: u16| unit == lower || unit == lower - 0x20;
    assert!(starts_with(&text, "www") == (same(text[0], 0x77) && same(text[1], 0x77) && same(text[2], 0x77)));
    assert!(!starts_with(&text, "home"));
}

/// ドライブとみなす列は、ドライブの文字と `:` か、区切りの他の文字と `|`。ファイルとみなす列は、ドライブの文字と `:` か、`\\` の後が `?` でないもの。
#[kani::proof]
#[kani::unwind(1)]
fn url_drives() {
    let text: [u16; 3] = kani::any();
    let letter = is_drive_letter(text[0]);
    assert!(rules::is_drive(&text, 0) == (text[1] == 0x7C && !matches!(text[0], 0x2F | 0x5C) || letter && text[1] == 0x3A));
    let served = text[0] == 0x5C && text[1] == 0x5C && text[2] != 0x3F;
    assert!(rules::is_file(&text, 0) == ((letter && text[1] == 0x3A) || served));
    assert!(!rules::is_file(&text, 3));
}

/// 印の始まりは `#` か列の終わりで、`?` が前にある初めの `#` は必ず印。
#[kani::proof]
#[kani::unwind(7)]
fn url_fragments() {
    let path: [u16; 5] = kani::any();
    let mark = fragment(&path);
    assert!(mark <= path.len());
    if mark < path.len() {
        assert!(path[mark] == 0x23);
    }
    if path[0] == 0x3F && path[1] == 0x23 {
        assert!(mark == 1);
    }
    let dots = rules::ends_with_dots(&path);
    assert!(!dots || path[4] == 0x2E);
}

/// スキームのある列は FORCE が無ければ変えず、旗が 0 か DEFAULT なら FORCE で必ず何かを付ける。飛ばす数は列の長さを越えない。
#[kani::proof]
#[kani::unwind(8)]
fn url_applied_flags() {
    let url: [u16; 4] = kani::any();
    let flags: u32 = kani::any();
    let answer = applied(&url, flags);
    if scheme_end(&url).is_some() && flags & 8 == 0 {
        assert!(answer == Applied::Kept);
    } else if flags == 0 || flags & 1 != 0 {
        assert!(answer != Applied::Kept);
    }
    match answer {
        Applied::Kept => {}
        Applied::Prefixed { skip, .. } => assert!(skip <= url.len()),
        Applied::File { skip } => assert!(flags & 4 != 0 && skip == 0),
    }
}

/// 部分の番号は 1 から 6 だけを受け、収まる答えは終わりの 0 まで大きさの中にある。
#[kani::proof]
#[kani::unwind(1)]
fn url_answers() {
    let number: u32 = kani::any();
    match part_of(number) {
        Ok(_) => assert!((1..=6).contains(&number)),
        Err(error) => assert!(if number == 0 { error == E_INVALIDARG } else { number >= 7 && error == E_UNEXPECTED }),
    }
    let len: usize = kani::any();
    let room: u32 = kani::any();
    match fitted(len, room) {
        Some((value, true)) => assert!(value as usize == len && value < room),
        Some((value, false)) => assert!(value as usize == len + 1 && value > room),
        None => assert!(len >= u32::MAX as usize),
    }
}
