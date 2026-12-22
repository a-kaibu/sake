//! ウィンドウの題名の欄のアイコン: WM_SETICON・WM_GETICON の既定の処理。
//!
//! Windows 実機 (guest/bigicon.golden・delphiapp.golden・menuicon.golden) で測った。
//!
//! - ウィンドウは大きいアイコン (ICON_BIG) と小さいアイコン (ICON_SMALL) を一つずつ持ち、WM_SETICON は替えて前のものを返す。
//!   クラスのアイコンは WM_GETICON に現れない。
//! - 小さいアイコンが無くて大きいアイコンがある間は、Windows が大きいアイコンから小さいものを一つ作って持つ。ICON_SMALL2 は
//!   小さいアイコンか、無ければ作ったもの、それも無ければ 0。ICON_SMALL は作ったものを見せない。
//! - 作るのは、大きいアイコンを別のものに替えたときと、小さいアイコンを NULL にしたとき (前から無くても作り直す)。同じ大きい
//!   アイコンに替えても作り直さない。作ったハンドルはウィンドウごとに別。作った後の最後のエラーは、資源のアイコンからなら 0、システムの
//!   アイコンからなら ERROR_INVALID_HANDLE。作らなければ変えない。
//! - 題名の欄の無いウィンドウや、システムメニューの無いウィンドウでも同じ。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

use super::cursor::Hcursor;
use super::defproc::{ICON_BIG, ICON_SMALL, ICON_SMALL2};
use super::{Hwnd, User};

/// 拒むときの名前。
const API: &str = "DefWindowProcA";

/// 替えられるアイコンの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// ICON_BIG。
    Big,
    /// ICON_SMALL。
    Small,
}

/// ウィンドウの持つアイコン (0 は無い)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TitleIcons {
    big: u32,
    small: u32,
    /// 大きいアイコンから作った小さいもの。[`TitleIcons::source`] が 0 でない間だけある。
    made: u32,
}

impl TitleIcons {
    /// 小さいアイコンを作る元 (作らないなら 0)。
    ///
    /// # 契約
    /// - 後: 小さいアイコンが無ければ大きいアイコン、あれば 0 @kani(user_title_icons)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn source(self) -> u32 {
        if self.small == 0 { self.big } else { 0 }
    }

    /// WM_GETICON の答え。
    ///
    /// # 契約
    /// - 拒む: ICON_SMALL・ICON_BIG・ICON_SMALL2 の他の種類なら `None`
    /// - 後: 種類のアイコン。ICON_SMALL2 は小さいアイコンか、無ければ作ったもの @kani(user_title_icons) @test(sake::guests bigicon::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Option<u32>)]
    pub(super) const fn answer(self, kind: u32) -> Option<u32> {
        match kind {
            ICON_BIG => Some(self.big),
            ICON_SMALL => Some(self.small),
            ICON_SMALL2 => Some(if self.small == 0 { self.made } else { self.small }),
            _ => None,
        }
    }

    /// `slot` を `icon` に替える。
    ///
    /// # 契約
    /// - 後: 前のアイコンと、替えた後のものと、小さいアイコンを作り直すか。作り直すのは作る元があって、大きいアイコンが別のものになったか、小さいアイコンを NULL にした (前から無くても) とき。作り直さなければ、元がある間は前に作ったものを持ち続け、無ければ持たない @kani(user_title_icons)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, Slot, u32) -> (u32, Self, bool))]
    pub(super) const fn replaced(self, slot: Slot, icon: u32) -> (u32, Self, bool) {
        let (old, mut next, changed) = match slot {
            Slot::Big => (self.big, Self { big: icon, ..self }, icon != self.big),
            Slot::Small => (self.small, Self { small: icon, ..self }, true),
        };
        let anew = changed && next.source() != 0;
        if changed {
            next.made = 0;
        }
        (old, next, anew)
    }

    /// 元から作ったアイコンを持たせる。
    ///
    /// # 契約
    /// - 後: 作ったアイコンが `made`、他は同じ @kani(user_title_icons)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, u32) -> Self)]
    pub(super) const fn with_made(self, made: u32) -> Self {
        Self { made, ..self }
    }
}

/// アイコンから小さいアイコンを作った後の最後のエラー。
///
/// # 契約
/// - 拒む: LoadIconA の返した共有のハンドルでなければ `None`
/// - 後: 資源のアイコンなら 0、システムのアイコンなら ERROR_INVALID_HANDLE @test(sake::guests bigicon::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u32) -> Option<WinError>)]
fn made_error(user: &User, icon: u32) -> Option<WinError> {
    if super::rescursor::is_loaded_icon(user, Hcursor(icon)) {
        return Some(WinError::SUCCESS);
    }
    super::icons::shared_icon(Hcursor(icon)).map(|_| WinError::INVALID_HANDLE)
}

/// WM_GETICON の既定の処理。
///
/// # 契約
/// - 拒む: ICON_SMALL・ICON_BIG・ICON_SMALL2 の他の種類は `Unsupported`
/// - 後: [`TitleIcons::answer`]。無いウィンドウには 0。最後のエラーは変えない @test(sake::guests bigicon::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn get(user: &User, handle: Hwnd, kind: u32) -> Result<Reply, End> {
    let icons = user.window(handle.0).map_or_else(Default::default, |window| window.title_icons);
    icons.answer(kind).map(Reply::Return).ok_or(unsupported(API, User32Case::OtherGetIcon))
}

/// WM_SETICON の既定の処理。
///
/// # 契約
/// - 拒む: ICON_SMALL・ICON_BIG の他の種類、NULL でも LoadIconA の返した共有のハンドルでもないアイコン、尽きたハンドルは `Unsupported`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: アイコンを替えて前のものを返す。[`TitleIcons::replaced`] が作り直すなら新しいハンドルで作り、最後のエラーを [`made_error`] にする @test(sake::guests bigicon::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, kind: u32, icon: u32) -> Result<Reply, End> {
    let slot = match kind {
        ICON_BIG => Slot::Big,
        ICON_SMALL => Slot::Small,
        _ => return Err(unsupported(API, User32Case::OtherSetIcon)),
    };
    if icon != 0 && made_error(ctx.dll(), icon).is_none() {
        return Err(unsupported(API, User32Case::OtherSetIcon));
    }
    let before = ctx.dll().window(handle.0).ok_or(state("ウィンドウが無い"))?.title_icons;
    let (old, mut icons, anew) = before.replaced(slot, icon);
    let error = if anew { made_error(ctx.dll(), icons.source()) } else { None };
    if error.is_some() {
        icons = icons.with_made(ctx.dll_mut().cursors.make_icon().ok_or(unsupported(API, User32Case::IconHandlesExhausted))?.0);
    }
    ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?.title_icons = icons;
    match error {
        Some(error) => ctx.fail(error, old),
        None => Ok(Reply::Return(old)),
    }
}
