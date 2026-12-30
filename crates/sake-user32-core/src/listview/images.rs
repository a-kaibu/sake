//! 一覧の像のリストと、拡張の様式の受け方。
//!
//! Windows 実機 (guest/listimages.golden) で測った決まり:
//! - LVM_SETIMAGELIST は前の像のリストを答える。小さい像のリストを与えると像の大きさを覚えて行の高さを決め直し、外しても変えない。
//! - LVS_SHAREIMAGELISTS の無い一覧は、壊すときに持っている像のリスト (小さい方と大きい方) を壊す。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::ex::{ExChange, Extended, HEADER, HEADLESS, row_for_icon};
use super::scroll::RowHeight;
use crate::cases::User32Case;

#[cfg(test)]
mod tests;

/// LVSIL_NORMAL と LVSIL_SMALL。
const NORMAL: u32 = 0;
const SMALL: u32 = 1;

/// 小さい像の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Icon {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

/// 一覧の像のリスト。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Images {
    /// 小さい像のリスト (0 は無い)。
    pub small: u32,
    /// 大きい像のリスト (0 は無い)。
    pub large: u32,
    /// 最後に与えた小さい像の大きさ。
    pub icon: Option<Icon>,
    /// 壊すときに像のリストを残すか (LVS_SHAREIMAGELISTS)。
    pub shared: bool,
}

/// LVM_SETIMAGELIST の引数と一覧のフォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    /// LVSIL_*。
    pub kind: u32,
    /// 像のリスト。
    pub handle: u32,
    /// 一覧に WM_SETFONT があったか。
    pub own_font: bool,
}

/// LVM_SETIMAGELIST の次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// 覚えて、前の像のリストを答える。
    Answer(u32),
    /// 像の大きさを comctl32 に問う。`old` は前の像のリスト。
    Measure {
        /// 前の小さい像のリスト。
        old: u32,
    },
}

/// 像のリストを受ける。
///
/// # 契約
/// - 拒む: 状態の像のリストと他の種類と、WM_SETFONT の後の小さい像 (行の高さを測っていない) は `ListItemForm` @test(a_list_is_kept_and_the_old_answered)
/// - 後: 大きい像と小さい像の 0 は覚えて前のもの、他の小さい像は大きさを問う @test(sake::guests listimages::the_default_host_matches_windows)
pub const fn set_list(images: &mut Images, Given { kind, handle, own_font }: Given) -> Result<Set, User32Case> {
    match kind {
        NORMAL => Ok(Set::Answer(core::mem::replace(&mut images.large, handle))),
        SMALL if handle == 0 => Ok(Set::Answer(core::mem::replace(&mut images.small, 0))),
        SMALL if !own_font => Ok(Set::Measure { old: images.small }),
        _ => Err(User32Case::ListItemForm),
    }
}

/// 覚えた像のリスト (LVM_GETIMAGELIST)。
///
/// # 契約
/// - 拒む: 状態の像のリストと他の種類は `ListItemForm` @test(a_list_is_kept_and_the_old_answered)
pub const fn list_of(images: Images, kind: u32) -> Result<u32, User32Case> {
    match kind {
        NORMAL => Ok(images.large),
        SMALL => Ok(images.small),
        _ => Err(User32Case::ListItemForm),
    }
}

/// 壊すときに次に壊す像のリストと、その後の残り (0 は無い)。壊すものが無ければ `None`。
///
/// # 契約
/// - 後: 残す様式でなければ小さい方、大きい方の順 @test(a_shared_list_is_kept) @test(sake::guests listimages::the_default_host_matches_windows)
#[must_use]
pub const fn destroyed(Images { small, large, shared, .. }: Images) -> Option<(u32, u32)> {
    if shared {
        return None;
    }
    let (first, rest) = if small == 0 { (large, 0) } else { (small, large) };
    if first == 0 {
        return None;
    }
    Some((first, rest))
}

/// 小さい像のリスト `handle` の大きさを覚えて、行の高さを返す。
///
/// # 契約
/// - 後: 行は [`row_for_icon`] @test(a_sized_icon_sets_the_row)
#[must_use]
pub fn sized(images: &mut Images, handle: u32, icon: Icon) -> RowHeight {
    images.small = handle;
    images.icon = Some(icon);
    row_for_icon(icon.height)
}

/// 一覧の像の幅 (像が無ければ 0)。
#[must_use]
pub fn width(images: Images) -> u32 {
    images.icon.map(|icon| icon.width).absent(Absent::Unset, 0)
}

/// 拡張の様式を受ける一覧。
#[derive(Clone, Copy, Debug)]
pub struct Styled {
    /// 前の様式。
    pub old: Extended,
    /// WM_SETFONT があったか。
    pub own_font: bool,
    /// 見出しを置かないか (LVS_NOCOLUMNHEADER)。
    pub headless: bool,
}

/// 新しい様式と、行の上の高さ。
///
/// # 契約
/// - 拒む: 動きを測っていない旗が立つか、見出しのある一覧の WM_SETFONT の後か、見出しの無い一覧の既定のフォントは
///   `UnmeasuredControlStyle` @test(a_style_needs_its_measured_font) @test(sake::guests dlglist::the_default_host_matches_windows)
/// - 後: [`ExChange::applied`] の様式と、見出し (無い一覧は空き) の高さ
pub const fn restyled(Styled { old, own_font, headless }: Styled, change: ExChange) -> Result<(Extended, u32), User32Case> {
    let new = change.applied(old);
    // 見出しの高さは既定のフォントで、見出しの無い一覧の空きはダイアログのフォントで測った (guest/listimages.golden・dlglist.golden)。
    if !new.measured() || own_font != headless {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    Ok((new, if headless { HEADLESS.0 } else { HEADER.0 }))
}
