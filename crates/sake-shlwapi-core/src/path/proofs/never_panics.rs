//! 働きごとに、任意の入力で止まらないことと範囲。

use super::any_text;
use super::any_unit;
use super::super::{Answer, Buffer, Op, apply};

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

/// [`never_panics`] を PathIsNetworkPath の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_network_path_never_panics() {
    never_panics(Op::IsNetworkPath);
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
