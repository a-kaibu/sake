//! パスの関数の規則 ([`super::rules`]) と初めの呼び出しの状態 ([`super::walks`]) の性質。Windows 実機との照合は
//! guest/pathgrid.h の格子 (rules/tests.rs と guest の縦断試験)。

use super::rules::join::{Part, appended, bare_root, below, joined, part_end, part_of, step_back};
use super::rules::{Buffer, Form};
use super::{Answer, FirstCall, Op, apply, walks};
use crate::run::CodePage;

/// 全ての働き (並びは [`Op`] の列挙子の順)。
const OPS: [Op; 24] = [
    Op::RemoveFileSpec,
    Op::FindFileName,
    Op::FindExtension,
    Op::RemoveBackslash,
    Op::AddBackslash,
    Op::StripPath,
    Op::IsRelative,
    Op::IsUnc,
    Op::IsRoot,
    Op::StripToRoot,
    Op::SkipRoot,
    Op::FindNextComponent,
    Op::GetDriveNumber,
    Op::RemoveExtension,
    Op::UnquoteSpaces,
    Op::RemoveBlanks,
    Op::IsFileSpec,
    Op::RemoveArgs,
    Op::GetArgs,
    Op::IsUncServer,
    Op::IsUncServerShare,
    Op::QuoteSpaces,
    Op::AddExtension,
    Op::RenameExtension,
];

/// 長さ 0 から 3 の任意の単位の文字列 (A は 0x00-0xFF、W は全ての単位、終わりの 0 は中に無い) と長さ 0 から 2 の任意の
/// 拡張子に、全ての形の `op` を施しても止まらず、返す位置は文字列の長さ以下 (PathAddBackslash は長さ + 1 以下) で、バッファは文字列と終わりの 0 より短くならず、
/// 文字列の後ろへ書くのは拡張子と `\`・`"` と終わりの 0 の分 (長さ + 拡張子の長さ + 2) まで。証明は働きごとに分ける
/// (全ての働きを一つにすると CI の 300 秒で終わらない)。
fn never_panics(op: Op) {
    // 単位は配列に一度だけ選び、長さごとにその先頭を見る (どの長さの性質も先頭の単位だけで決まるので、範囲は長さごとに
    // 選ぶのと同じ)。長さは決まった値ごとに確かめる。`Vec` に集めた列や記号の長さでは、長さが定数として伝わらず、
    // 繰り返しが展開の上限まで広がる。
    let (form, units) = any_text::<3>();
    let ext_units = [any_unit(form), any_unit(form)];
    for len in 0..=3usize {
        // 拡張子を読むのは PathAddExtension と PathRenameExtension だけ (他の働きは空の拡張子で同じ)。
        let longest_ext = if matches!(op, Op::AddExtension | Op::RenameExtension) { 2 } else { 0 };
        for ext_len in 0..=longest_ext {
            let (text, ext) = (&units[..len], &ext_units[..ext_len]);
            let mut buffer = Buffer::new(text);
            let answer = apply(form, op, text, ext, &mut buffer);
            if let Answer::Place(Some(place)) = answer {
                // PathAddBackslash は足した `\` の後ろの終わりの 0 を指す (長さ + 1 まで)。
                assert!(place <= text.len() + usize::from(op == Op::AddBackslash));
            }
            if let Answer::Number(number) = answer {
                assert!((-1..26).contains(&number));
            }
            assert!(buffer.units().len() > text.len());
            assert!(buffer.units().len() <= text.len() + ext.len() + 3);
        }
    }
}

/// [`never_panics`] を PathRemoveFileSpec の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_file_spec_never_panics() {
    never_panics(Op::RemoveFileSpec);
}

/// [`never_panics`] を PathFindFileName の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_file_name_never_panics() {
    never_panics(Op::FindFileName);
}

/// [`never_panics`] を PathFindExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_extension_never_panics() {
    never_panics(Op::FindExtension);
}

/// [`never_panics`] を PathRemoveBackslash の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_backslash_never_panics() {
    never_panics(Op::RemoveBackslash);
}

/// [`never_panics`] を PathAddBackslash の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_add_backslash_never_panics() {
    never_panics(Op::AddBackslash);
}

/// [`never_panics`] を PathStripPath の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_strip_path_never_panics() {
    never_panics(Op::StripPath);
}

/// [`never_panics`] を PathIsRelative の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_relative_never_panics() {
    never_panics(Op::IsRelative);
}

/// [`never_panics`] を PathIsUnc の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_never_panics() {
    never_panics(Op::IsUnc);
}

/// [`never_panics`] を PathIsRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_root_never_panics() {
    never_panics(Op::IsRoot);
}

/// [`never_panics`] を PathStripToRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_strip_to_root_never_panics() {
    never_panics(Op::StripToRoot);
}

/// [`never_panics`] を PathSkipRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_skip_root_never_panics() {
    never_panics(Op::SkipRoot);
}

/// [`never_panics`] を PathFindNextComponent の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_next_component_never_panics() {
    never_panics(Op::FindNextComponent);
}

/// [`never_panics`] を PathGetDriveNumber の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_get_drive_number_never_panics() {
    never_panics(Op::GetDriveNumber);
}

/// [`never_panics`] を PathRemoveExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_extension_never_panics() {
    never_panics(Op::RemoveExtension);
}

/// [`never_panics`] を PathUnquoteSpaces の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_unquote_spaces_never_panics() {
    never_panics(Op::UnquoteSpaces);
}

/// [`never_panics`] を PathRemoveBlanks の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_blanks_never_panics() {
    never_panics(Op::RemoveBlanks);
}

/// [`never_panics`] を PathIsFileSpec の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_file_spec_never_panics() {
    never_panics(Op::IsFileSpec);
}

/// [`never_panics`] を PathRemoveArgs の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_args_never_panics() {
    never_panics(Op::RemoveArgs);
}

/// [`never_panics`] を PathGetArgs の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_get_args_never_panics() {
    never_panics(Op::GetArgs);
}

/// [`never_panics`] を PathIsUncServer の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_server_never_panics() {
    never_panics(Op::IsUncServer);
}

/// [`never_panics`] を PathIsUncServerShare の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_server_share_never_panics() {
    never_panics(Op::IsUncServerShare);
}

/// [`never_panics`] を PathQuoteSpaces の規則に。
#[kani::proof]
#[kani::unwind(7)]
fn path_quote_spaces_never_panics() {
    never_panics(Op::QuoteSpaces);
}

/// [`never_panics`] を PathAddExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_add_extension_never_panics() {
    never_panics(Op::AddExtension);
}

/// [`never_panics`] を PathRenameExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_rename_extension_never_panics() {
    never_panics(Op::RenameExtension);
}

/// 初めの呼び出し: 初めて字を歩く呼び出しだけが一度だけ真で、いつも済んだ状態になる。長さ 3 までの任意の文字列で、空の文字列と、根の形だけを
/// 見る四つの働きは歩かず、書き換える働きのうち必ず歩くものは空でなければ歩く。
#[kani::proof]
#[kani::unwind(5)]
fn path_first_call() {
    let mut first = if kani::any() { FirstCall::Fresh } else { FirstCall::Done };
    let fresh = first == FirstCall::Fresh;
    assert_eq!(first.begin_ansi(), fresh);
    assert!(first == FirstCall::Done && !first.begin_ansi());
    let (form, units) = any_text::<3>();
    let op = OPS[usize::from(kani::any::<u8>()) % OPS.len()];
    assert!(!walks(form, op, &[]));
    for len in 1..=3usize {
        let walked = walks(form, op, &units[..len]);
        if matches!(op, Op::IsRelative | Op::IsUnc | Op::GetDriveNumber | Op::UnquoteSpaces) {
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
        1 => Form::Ansi(CodePage::Western),
        _ => Form::Ansi(CodePage::Japanese),
    };
    (form, core::array::from_fn(|_| any_unit(form)))
}

/// 形 `form` の、終わりの 0 でない任意の単位。
fn any_unit(form: Form) -> u16 {
    let wide = matches!(form, Form::Wide);
    kani::any_where(|&unit: &u16| unit != 0 && (wide || unit <= 0xFF))
}

/// 任意の属性で、PathIsDirectory の答えが FILE_ATTRIBUTE_DIRECTORY のビットだけで、PathFileExists の答えがいつも TRUE であること。
#[kani::proof]
#[kani::unwind(1)]
fn path_look_answers() {
    let bits: u32 = kani::any();
    let answer = super::join::directory_answer(bits);
    assert!(answer & !0x10 == 0 && answer == bits & 0x10);
    assert_eq!(super::join::exists_answer(bits), 1);
}
