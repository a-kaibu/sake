//! 列を足すときの LVCOLUMN の欄。
//!
//! Windows 実機 (guest/dlglist.golden): LVCF_FMT の無い列は左寄せで、書式の欄は読まない。LVCF_SUBITEM で足す位置と同じ
//! 副項目を指すと、LVCF_SUBITEM の無いときと同じに足し、副項目の文字はその列のもの。

use sake_winapi::encoding::Encoding;
use crate::cases::User32Case;

/// LVCF_WIDTH・LVCF_TEXT。
const BASIC: u32 = 0x0006;
/// LVCF_FMT。
const FORMAT: u32 = 0x0001;
/// LVCF_SUBITEM。
const SUBITEM: u32 = 0x0008;
/// LVCF_ORDER。
pub const ORDER: u32 = 0x0020;

/// LVCOLUMN の読んだ欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 有効な欄の旗。
    pub mask: u32,
    /// 書式。
    pub format: u32,
    /// 副項目の番号。
    pub subitem: u32,
}

/// 番号 `at` に足した列が覚える iSubItem。
///
/// # 契約
/// - 後: LVCF_SUBITEM があれば欄の値、無ければ 0 @test(the_subitem_flag_changes_nothing_at_its_own_position)
#[must_use]
pub const fn kept_subitem(asked: Asked) -> u32 {
    if asked.mask & SUBITEM != 0 { asked.subitem } else { 0 }
}

/// 番号 `at` に足す列の書式。測っていない旗の組と、足す位置と違う副項目は `None`。
#[must_use]
pub const fn inserted_format(asked: Asked, at: u32) -> Option<u32> {
    let Asked { mask, format, subitem } = asked;
    if mask & SUBITEM != 0 && subitem != at {
        return None;
    }
    match mask & !(SUBITEM | ORDER) {
        BASIC => Some(0),
        fields if fields == BASIC | FORMAT => Some(format),
        _ => None,
    }
}

/// LVM_SETCOLUMNWIDTH の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthAsk {
    /// 画素の幅。
    Fixed(u32),
    /// LVSCW_AUTOSIZE。
    Auto,
    /// LVSCW_AUTOSIZE_USEHEADER。
    Header,
}

/// lParam の下位の語 (MAKELPARAM) か、符号を広げた値としての指定。他の値は `None`。
#[must_use]
pub const fn width_asked(lparam: u32) -> Option<WidthAsk> {
    match (lparam >> 16, lparam & 0xFFFF) {
        (0 | 0xFFFF, 0xFFFF) => Some(WidthAsk::Auto),
        (0 | 0xFFFF, 0xFFFE) => Some(WidthAsk::Header),
        (0, width) if width < 0x8000 => Some(WidthAsk::Fixed(width)),
        _ => None,
    }
}

/// 列の中身の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    /// 番号 0 の列。
    pub first: bool,
    /// 一番広い項目の文字の幅。項目が無ければ `None`。
    pub widest: Option<u32>,
}

/// LVSCW_AUTOSIZE の幅。番号 0 の列は文字に 8 を足し (項目が無ければ 6)、他の列は 12 を足す (Windows 実機 guest/dlglist.golden)。
#[must_use]
pub const fn auto_width(content: Content) -> Option<u32> {
    let margin = if content.first { 8 } else { 12 };
    match content.widest {
        Some(widest) => widest.checked_add(margin),
        None => Some(if content.first { 6 } else { 12 }),
    }
}

/// クライアントの幅 `client` から他の列の幅 `others` を引いた残り。他の列がはみ出せば `None`。
#[must_use]
pub fn rest_width(client: u32, others: &[u32]) -> Option<u32> {
    others.iter().try_fold(client, |left, &width| left.checked_sub(width))
}

/// 幅を替える列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widening {
    /// 列の数。
    pub count: usize,
    /// 列の番号。
    pub column: u32,
    /// 親が UTF-16 の知らせを受けるか。
    pub encoding: Encoding,
    /// LVM_SETCOLUMNWIDTH の lParam。
    pub lparam: u32,
}

/// LVM_SETCOLUMNWIDTH の指定。無い列は `None` (FALSE)。
///
/// # 契約
/// - 拒む: ANSI の知らせを受ける親と、測っていない指定は `ListItemForm` @test(only_an_existing_column_of_a_unicode_parent_is_asked)
pub fn widening(Widening { count, column, encoding, lparam }: Widening) -> Result<Option<WidthAsk>, User32Case> {
    if !usize::try_from(column).is_ok_and(|at| at < count) {
        return Ok(None);
    }
    if encoding == Encoding::Ansi {
        return Err(User32Case::ListItemForm);
    }
    width_asked(lparam).map(Some).ok_or(User32Case::ListItemForm)
}

/// LVSCW_AUTOSIZE_USEHEADER の列と、一覧のクライアントの幅。
#[derive(Clone, Copy, Debug)]
pub struct Sizing<'a> {
    /// 列の幅 (並びの順)。
    pub widths: &'a [u32],
    /// 列の番号。
    pub at: usize,
    /// クライアントの幅。
    pub client: u32,
}

/// 最後の列なら、他の列の残り。
///
/// # 契約
/// - 拒む: 一列だけの一覧の最後の列と、他の列がはみ出すものは `ListItemForm` @test(only_the_last_column_takes_the_rest)
pub fn last_rest(Sizing { widths, at, client }: Sizing<'_>) -> Result<Option<u32>, User32Case> {
    if widths.len().checked_sub(1) != Some(at) {
        return Ok(None);
    }
    if at == 0 {
        return Err(User32Case::ListItemForm);
    }
    let others = widths.get(..at).ok_or(User32Case::ListItemForm)?;
    rest_width(client, others).map(Some).ok_or(User32Case::ListItemForm)
}

/// LVSCW_AUTOSIZE_USEHEADER を決める幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fitting {
    /// 見出しの文字の幅。
    pub heading: u32,
    /// [`auto_width`] の幅。
    pub content: u32,
    /// 最後の列なら、一覧のクライアントの幅から他の列の幅を引いた残り。
    pub rest: Option<u32>,
}

/// LVSCW_AUTOSIZE_USEHEADER の幅。見出しの文字に 12 を足した幅と中身の幅の大きい方、最後の列は残り。残りがその幅より狭い形は
/// 測っていないので `None` (Windows 実機 guest/dlglist.golden)。
#[must_use]
pub fn header_width(fit: Fitting) -> Option<u32> {
    let wanted = fit.heading.checked_add(12)?.max(fit.content);
    match fit.rest {
        Some(rest) => (rest >= wanted).then_some(rest),
        None => Some(wanted),
    }
}

/// LVS_SHAREIMAGELISTS (一覧はイメージリストを壊さない)。
pub const LVS_SHAREIMAGELISTS: u32 = 0x0040;
/// LVS_EDITLABELS (ラベルを押すと編集を始める)。
pub const LVS_EDITLABELS: u32 = 0x0200;
/// LVS_NOCOLUMNHEADER (見出しを置かない)。
pub const LVS_NOCOLUMNHEADER: u32 = 0x4000;
/// LVS_NOSORTHEADER (見出しを押しても並べ替えない)。
pub const LVS_NOSORTHEADER: u32 = 0x8000;

/// 様式 `rest` から、測った四つの指定を除いた残り。
///
/// # 契約
/// - 後: 上の四つの印だけを除いたもの @test(the_measured_options_are_the_only_ones_removed)
#[must_use]
pub const fn without_options(rest: u32) -> u32 {
    rest & !(LVS_SHAREIMAGELISTS | LVS_EDITLABELS | LVS_NOCOLUMNHEADER | LVS_NOSORTHEADER)
}

#[cfg(test)]
mod tests {
    use super::{Asked, BASIC, Content, FORMAT, Fitting, SUBITEM, WidthAsk, auto_width, header_width, inserted_format, kept_subitem, rest_width, width_asked, without_options};
    use super::{Sizing, Widening, last_rest, widening};
    use sake_winapi::encoding::Encoding;
    use crate::cases::User32Case;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn the_subitem_flag_changes_nothing_at_its_own_position(with_format: bool, format: u32, at: u32, subitem: u32) {
            let mask = if with_format { BASIC | FORMAT } else { BASIC };
            let plain = inserted_format(Asked { mask, format, subitem }, at);
            prop_assert_eq!(plain, Some(if with_format { format } else { 0 }));
            prop_assert_eq!(inserted_format(Asked { mask: mask | SUBITEM, format, subitem: at }, at), plain);
            let other = inserted_format(Asked { mask: mask | SUBITEM, format, subitem }, at);
            prop_assert_eq!(other, plain.filter(|_| subitem == at));
            prop_assert_eq!(kept_subitem(Asked { mask, format, subitem }), 0);
            prop_assert_eq!(kept_subitem(Asked { mask: mask | SUBITEM, format, subitem }), subitem);
        }

        #[test]
        fn a_width_ask_is_the_low_word(width in 0u32..0x8000) {
            prop_assert_eq!(width_asked(width), Some(WidthAsk::Fixed(width)));
            prop_assert_eq!(width_asked(u32::MAX), Some(WidthAsk::Auto));
            prop_assert_eq!(width_asked(0xFFFF), Some(WidthAsk::Auto));
            prop_assert_eq!(width_asked(0xFFFE), Some(WidthAsk::Header));
            prop_assert_eq!(width_asked(0x0001_0000 | width), None);
        }

        #[test]
        fn a_fitted_column_holds_its_heading_and_content(first: bool, widest in proptest::option::of(0u32..1000), heading in 0u32..1000, rest in proptest::option::of(0u32..3000)) {
            let content = auto_width(Content { first, widest });
            prop_assert!(content >= widest);
            let content = content.unwrap();
            let fitted = header_width(Fitting { heading, content, rest });
            let wanted = content.max(heading.saturating_add(12));
            let expected = rest.map_or(Some(wanted), |rest| (rest >= wanted).then_some(rest));
            prop_assert_eq!(fitted, expected);
        }
    }

    proptest! {
        #[test]
        fn the_measured_options_are_the_only_ones_removed(style: u32) {
            prop_assert_eq!(without_options(style), style & !0xC240);
        }

        #[test]
        fn the_rest_and_the_others_fill_the_client(client: u32, others in proptest::collection::vec(0u32..5000, 0..4)) {
            let total: u64 = others.iter().map(|&width| u64::from(width)).sum();
            prop_assert_eq!(rest_width(client, &others).map(u64::from), u64::from(client).checked_sub(total));
        }
    }

    proptest! {
        #[test]
        fn only_an_existing_column_of_a_unicode_parent_is_asked(count in 0usize..4, column in 0u32..6, encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)], width in 0u32..100) {
            let got = widening(Widening { count, column, encoding, lparam: width });
            let present = usize::try_from(column).is_ok_and(|at| at < count);
            let expected = match (present, encoding) {
                (false, _) => Ok(None),
                (true, Encoding::Ansi) => Err(User32Case::ListItemForm),
                (true, Encoding::Wide) => Ok(Some(WidthAsk::Fixed(width))),
            };
            prop_assert_eq!(got, expected);
        }

        #[test]
        fn only_the_last_column_takes_the_rest(widths in proptest::collection::vec(0u32..100, 1..5), at in 0usize..5, client in 0u32..500) {
            let got = last_rest(Sizing { widths: &widths, at, client });
            if at.checked_add(1) != Some(widths.len()) {
                prop_assert_eq!(got, Ok(None));
            } else if at == 0 {
                prop_assert_eq!(got, Err(User32Case::ListItemForm));
            } else {
                prop_assert_eq!(Some(got.ok().flatten()), widths.get(..at).map(|others| rest_width(client, others)));
            }
        }
    }
}
