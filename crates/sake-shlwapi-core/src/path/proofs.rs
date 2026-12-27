//! パスの関数の規則 ([`super`]) と初めの呼び出しの状態 ([`super::walks`]) の性質。Windows 実機との照合は
//! guest/pathgrid.h の格子 (rules/tests.rs と guest の縦断試験)。

mod never_panics;

use super::{Answer, Buffer, Form, Op, Part, Walk, appended, apply, bare_root, below, joined, part_end, part_of, step_back, walks};

/// 字を歩くか: 長さ 3 までの任意の文字列で、空の文字列と、根の形だけを
/// 見る四つの働きは歩かず、書き換える働きのうち必ず歩くものは空でなければ歩く。
#[kani::proof]
#[kani::unwind(5)]
fn path_first_call() {
    let (form, units) = any_text::<3>();
    let op = Op::ALL[usize::from(kani::any::<u8>()) % Op::ALL.len()];
    assert!(!walks(form, op, &[]));
    for len in 1..=3usize {
        let walked = walks(form, op, &units[..len]);
        if matches!(op, Op::IsRelative | Op::IsUnc | Op::IsNetworkPath | Op::GetDriveNumber | Op::UnquoteSpaces) {
            assert!(!walked);
        }
        if matches!(op, Op::RemoveFileSpec | Op::FindFileName | Op::RemoveBlanks | Op::RenameExtension) {
            assert!(walked);
        }
    }
}

/// 長さ 4 の任意の道筋と任意の始めの位置で、部分の終わりが `\` か道筋の終わりで、戻らないこと。部分の種類が `.` の数だけで決まること。
#[kani::proof]
#[kani::unwind(6)]
fn path_part_bounds() {
    let (form, units) = any_text::<4>();
    let from = kani::any_where(|&from: &usize| from <= 4);
    let end = part_end(form, &units, from);
    assert!(end >= from && end <= 4);
    assert!(end == 4 || units[end] == 0x5C);
    let part = &units[..end];
    let dots = part.iter().all(|&unit| unit == 0x2E);
    let kind = part_of(part);
    assert_eq!(kind == Part::Here, dots && end == 1);
    assert_eq!(kind == Part::Up, dots && end == 2);
}

/// 長さ 4 の任意の書いた道筋から戻る位置が、`.` では元か一つ前、`..` ではそれより後ろに行かず、0 か `\` の位置であること。
#[kani::proof]
#[kani::unwind(6)]
fn path_step_back_bounds() {
    let (form, units) = any_text::<4>();
    let buffer = Buffer::new(&units);
    let n = kani::any_where(|&n: &usize| n <= 4);
    let kept = step_back(form, &buffer, n, false);
    assert!(kept == n || (kept + 1 == n && units[kept] == 0x5C));
    let up = step_back(form, &buffer, n, true);
    assert!(up <= kept && (up == 0 || units[up] == 0x5C));
}

/// 長さ 3 までの任意の書いた道筋で、戻らない根が `\`・`\\`・根のドライブの文字の `X:\` だけであること。
#[kani::proof]
#[kani::unwind(5)]
fn path_bare_root_forms() {
    let (form, units) = any_text::<3>();
    assert!(!bare_root(form, &[]));
    assert_eq!(bare_root(form, &units[..1]), units[0] == 0x5C);
    assert_eq!(bare_root(form, &units[..2]), units[0] == 0x5C && units[1] == 0x5C);
    let disk = bare_root(form, &units);
    assert!(!disk || (units[1] == 0x3A && units[2] == 0x5C));
    let latin = u8::try_from(units[0]).is_ok_and(|unit| unit.is_ascii_alphabetic());
    assert!(disk || !latin || units[1] != 0x3A || units[2] != 0x5C);
}

/// 長さ 2 の任意の二つの道筋をつなぐと、左、多くても一つの `\`、右の順に並び、`\` を足さないのは左が `\` で終わるときだけであること。
/// 相対と見る道筋が `\` で始まらないこと。
#[kani::proof]
#[kani::unwind(6)]
fn path_combine_joins() {
    let (form, units) = any_text::<4>();
    let (left, right) = units.split_at(2);
    let whole = joined(form, left, right);
    let added = whole.len() - 4;
    assert!(added <= 1 && whole[0] == left[0] && whole[1] == left[1]);
    assert!(if added == 0 { left[1] == 0x5C } else { whole[2] == 0x5C });
    assert!(whole[2 + added] == right[0] && whole[3 + added] == right[1]);
    assert!(!below(form, right) || right[0] != 0x5C);
}

/// 長さ 3 の任意の足す道筋から外すのが初めの `\` だけで、外したら残りが `\` で始まらないこと。
#[kani::proof]
#[kani::unwind(6)]
fn path_append_names() {
    let (form, units) = any_text::<3>();
    let kept = appended(form, &units);
    let cut = 3 - kept.len();
    assert!(units[..cut].iter().all(|&unit| unit == 0x5C));
    assert!(kept.first() != Some(&0x5C) || (cut == 0 && units[1] == 0x5C));
}

/// 任意の形と、終わりの 0 を含まない任意の `N` 単位 (A は 0xFF まで)。
fn any_text<const N: usize>() -> (Form, [u16; N]) {
    let form = match kani::any::<u8>() % 3 {
        0 => Form::Wide,
        1 => Form::Ansi(Walk::Single),
        _ => Form::Ansi(Walk::Paired(|byte| matches!(byte, 0x81..=0x9F | 0xE0..=0xFC))),
    };
    (form, core::array::from_fn(|_| any_unit(form)))
}

/// 形 `form` の、終わりの 0 でない任意の単位。
fn any_unit(form: Form) -> u16 {
    let wide = matches!(form, Form::Wide);
    kani::any_where(|&unit: &u16| unit != 0 && (wide || unit <= 0xFF))
}
