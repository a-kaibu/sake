//! 題名の欄のアイコンを尋ねる印と、それを使う様式の変化 (shell32 の DragAcceptFiles と WM_STYLECHANGED の既定の処理)。
//!
//! Windows 実機 guest/dragaccept.golden: ウィンドウごとに WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を一度だけ送る。
//! 枠の変化 (DrawMenuBar)・WM_NCACTIVATE の既定の処理・WM_STYLECHANGED の既定の処理のうち最初のものが送り、後のものは
//! 送らない。最後のエラーを 0 にするのはプロセスで最初の一度だけ。

#[cfg(kani)]
mod proofs;

use crate::seq::Words;
use sake_user32_core::template::Styles;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

use core::num::NonZeroU32;

use super::cursor::Hcursor;
use super::icons::Copied;
use super::defproc::{ICON_CAPTION, WM_GETICON, WM_NCUAHDRAWCAPTION, WM_STYLECHANGED, WM_STYLECHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, User};

/// GWL_EXSTYLE (WM_STYLECHANGED の wParam)。
pub(super) const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
/// GWL_STYLE (WM_STYLECHANGED の wParam)。
pub(super) const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// WS_EX_ACCEPTFILES。
pub(super) const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;

/// 題名の欄にアイコンを描く様式か。システムメニューの無い題名の欄はアイコンの場所が無く、Windows は尋ねない
/// (Windows 実機 guest/hidfocus.golden)。
///
/// # 契約
/// - 後: WS_CAPTION の二つのビットと WS_SYSMENU が共に立っていれば真 @kani(user_shows_icon) @test(sake::guests hidfocus::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
pub(super) const fn shows_icon(style: u32) -> bool {
    super::frame::captioned(style) && style & super::frame::WS_SYSMENU != 0
}

/// 題名の欄が画面に出ているか。
///
/// # 契約
/// - 後: 見えていて題名の枠 (WS_CAPTION の両方のビット) があれば真 @test(sake::guests sdlwindow::the_default_host_matches_windows) @test(sake::guests iconvis::the_default_host_matches_windows)
#[must_use]
pub(super) const fn shown(window: &super::Window) -> bool {
    window.visible() && super::frame::captioned(window.style)
}

/// ウィンドウの小さいアイコン。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Small {
    /// 無い。
    #[default]
    None,
    /// WM_SETICON の ICON_SMALL で置いたアイコン。
    Given(NonZeroU32),
    /// 大きいアイコンから作ったアイコン (小さいアイコンを置いていないとき)。
    Made(NonZeroU32),
}

/// ウィンドウのアイコンの覚え (WM_SETICON・WM_GETICON) と、題名の欄のためにアイコンを尋ねたか。
///
/// Windows 実機 (guest/seticon.golden・iconown.golden): WM_SETICON は種類ごとの前のアイコンを返し、尋ねた印を消す。小さいアイコンを
/// 置いていなければ、大きいアイコンから小さいアイコンを作り、ICON_SMALL2 だけがそれを答える。大きいアイコンが同じなら作り直さない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Icons {
    /// WM_SETICON の ICON_BIG のアイコン。
    #[save(1)]
    big: Option<NonZeroU32>,
    /// 小さいアイコン ([`Icons::small`])。
    #[save(2)]
    small: Option<NonZeroU32>,
    /// 小さいアイコンが、大きいアイコンから作ったものか。
    #[save(3)]
    made: bool,
    /// 題名の欄のアイコンを WM_GETICON で尋ねたか。Windows 実機 guest/dragaccept.golden: 枠の変化 (SetMenu・DrawMenuBar・
    /// SWP_FRAMECHANGED・スクロールバーの範囲・動かす SetWindowPos)・WM_NCACTIVATE の既定の処理・WM_STYLECHANGED の既定の処理のうち
    /// 最初のものが尋ね、次の WM_SETICON まで尋ねない (guest/ncactcap.golden・menuicon.golden・seticon.golden も)。
    #[save(4)]
    asked: bool,
}

/// アイコンの種類 (WM_SETICON・WM_GETICON の wParam)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// ICON_SMALL2 (WM_GETICON だけ)。
    #[save(1)]
    SmallOrMade,
    /// ICON_SMALL。
    #[save(2)]
    Small,
    /// ICON_BIG。
    #[save(3)]
    Big,
}

impl Kind {
    /// WM_GETICON の wParam の種類。
    ///
    /// # 契約
    /// - 拒む: 0・1・2 の他なら `None`
    /// - 後: 0 は ICON_SMALL、1 は ICON_BIG、2 は ICON_SMALL2 @kani(user_icon_kind)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Kind>)]
    pub(super) const fn of(word: u32) -> Option<Kind> {
        match word {
            0 => Some(Kind::Small),
            1 => Some(Kind::Big),
            2 => Some(Kind::SmallOrMade),
            _ => None,
        }
    }

    /// WM_GETICON の wParam。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: [`Kind::of`] の逆 @kani(user_icon_kind)
    ///
    /// 篩型で絞らない: 種類はどれでも (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn word(self) -> u32 {
        match self {
            Kind::Small => 0,
            Kind::Big => 1,
            Kind::SmallOrMade => 2,
        }
    }

    /// 題名の欄のために尋ねる順 (ICON_SMALL2・ICON_SMALL・ICON_BIG) の次の種類。
    ///
    /// # 契約
    /// - 拒む: 最後の ICON_BIG なら `None`
    /// - 後: 順の次の種類 @kani(user_icon_kind)
    ///
    /// 篩型で絞らない: 種類はどれでも (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> Option<Kind>)]
    pub(super) const fn next(self) -> Option<Kind> {
        match self {
            Kind::SmallOrMade => Some(Kind::Small),
            Kind::Small => Some(Kind::Big),
            Kind::Big => None,
        }
    }
}

/// 置いた後の小さいアイコンの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Making {
    /// 覚えの小さいアイコンのまま。
    Keep,
    /// このアイコンから小さいアイコンを作る。
    From(NonZeroU32),
}

impl Icons {
    /// 小さいアイコン。
    ///
    /// # 契約
    /// - 後: [`Icons::with`] で置いたもの @kani(user_icons_set)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self) -> Small)]
    const fn small(self) -> Small {
        match (self.small, self.made) {
            (None, _) => Small::None,
            (Some(icon), false) => Small::Given(icon),
            (Some(icon), true) => Small::Made(icon),
        }
    }

    /// 小さいアイコンを `small` にした覚え。
    ///
    /// # 契約
    /// - 後: 小さいアイコンだけが替わる @kani(user_icons_set)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, Small) -> Icons)]
    const fn with(self, small: Small) -> Icons {
        let (small, made) = match small {
            Small::None => (None, false),
            Small::Given(icon) => (Some(icon), false),
            Small::Made(icon) => (Some(icon), true),
        };
        Icons { small, made, ..self }
    }

    /// 今のアイコンで、題名の欄のアイコンをもう尋ねたか。
    ///
    /// # 契約
    /// - 後: 尋ねた印 @test(sake::guests fullwin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn asked(&self) -> bool {
        self.asked
    }

    /// WM_GETICON の答え (無ければ 0)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: ICON_BIG は大きいアイコン、ICON_SMALL は置いた小さいアイコン、ICON_SMALL2 は置いたか作った小さいアイコン。無ければ 0 @kani(user_icons_set)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, Kind) -> u32)]
    pub(super) const fn get(self, kind: Kind) -> u32 {
        let icon = match (kind, self.small()) {
            (Kind::Big, _) => self.big,
            (Kind::Small | Kind::SmallOrMade, Small::Given(icon)) | (Kind::SmallOrMade, Small::Made(icon)) => Some(icon),
            (Kind::Small, Small::Made(_)) | (Kind::Small | Kind::SmallOrMade, Small::None) => None,
        };
        match icon {
            Some(icon) => icon.get(),
            None => 0,
        }
    }

    /// WM_SETICON で大きい (`big`) か小さいアイコンを `icon` にした後の覚えと、小さいアイコンを作るか。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 置いた種類だけが `icon` になり、尋ねた印は消える。小さいアイコンが無くて大きいアイコンが在るとき、大きいアイコンを同じものに替えただけなら前に作ったもののまま、他は (小さいアイコンを前から無いのに NULL にしたときも) 大きいアイコンから作る (guest/bigicon.golden の small.null.twice)。大きいアイコンが無ければ作ったものは消える @kani(user_icons_set)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, bool, Option<NonZeroU32>) -> (Icons, Making))]
    pub(super) fn set(self, big: bool, icon: Option<NonZeroU32>) -> (Icons, Making) {
        let after = if big { icon } else { self.big };
        let given = match (big, self.small()) {
            (false, _) => icon,
            (true, Small::Given(small)) => Some(small),
            (true, Small::None | Small::Made(_)) => None,
        };
        let (small, making) = match (given, after, self.small()) {
            (Some(small), _, _) => (Small::Given(small), Making::Keep),
            (None, None, _) => (Small::None, Making::Keep),
            (None, Some(_), Small::Made(made)) if big && after == self.big => (Small::Made(made), Making::Keep),
            (None, Some(source), _) => (Small::None, Making::From(source)),
        };
        (Icons { big: after, asked: false, ..self }.with(small), making)
    }

    /// 大きいアイコンから作った小さいアイコンを置いた覚え。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 小さいアイコンだけが作った `made` になる @kani(user_icons_set)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, NonZeroU32) -> Icons)]
    pub(super) const fn made(self, made: NonZeroU32) -> Icons {
        self.with(Small::Made(made))
    }
}

/// `handle` が、どれかのウィンドウの大きいアイコンから作った小さいアイコンか。
///
/// # 契約
/// - 後: あるウィンドウが今持つ、作ったアイコンなら真 @test(a_made_icon_is_known_while_its_window_lives)
pub(super) fn made(user: &User, handle: super::cursor::Hcursor) -> bool {
    user.windows.values().any(|window| matches!(window.icons.small(), Small::Made(icon) if icon.get() == handle.0))
}

/// ウィンドウ `handle` の題名の欄のアイコンを尋ねる段 ([`Step::AskIcons`]) の中身。
///
/// # 契約
/// - 拒む: なし
/// - 後: 題名の欄の無いウィンドウと無いウィンドウは段が無い (guest/ownedpop.golden の pos.top、guest/oncecapframe.golden の bare)。前の WM_SETICON から既に尋ねたウィンドウと、システムメニューの無いウィンドウと、題名の欄にアイコンの無い道具のウィンドウ ([`super::frame::tool_window`]) は、プロセスで最初なら最後のエラーを 0 にするだけ (guest/vclform.golden・oncecapframe.golden)。他は (枠を描き直すたびに尋ねるダイアログの枠のウィンドウ [`super::frame::modal_window`] を除いて) 尋ねた印を付け、プロセスで最初なら最後のエラーを 0 にし、WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に 0 でない答えまで送る ([`answered`]) @test(sake::guests dragaccept::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows) @test(sake::guests seticon::the_default_host_matches_windows) @test(sake::guests oncecapframe::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (印を付けるだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Vec<Step>)]
pub(super) fn ask_icons(user: &mut User, handle: Hwnd) -> Vec<Step> {
    let loaded = user.local.caption_icons_loaded;
    let Some(window) = user.windows.get_mut(handle).filter(|window| super::frame::captioned(window.style)) else { return Vec::new() };
    if window.icons.asked || !shows_icon(window.style) || super::frame::tool_window(Styles { style: window.style, ex_style: window.ex_style }) {
        // 二度目からは何も送らないので、列を始めない。
        return if loaded { Vec::new() } else { vec![Step::LoadCaption] };
    }
    window.icons.asked = !super::frame::modal_window(Styles { style: window.style, ex_style: window.ex_style });
    vec![Step::LoadCaption, ask(handle, Kind::SmallOrMade)]
}

/// 種類 `kind` のアイコンを尋ねる段。
///
/// # 契約
/// - 拒む: なし
/// - 後: 答えを [`answered`] で見る WM_GETICON (`kind`、0) @test(sake::guests seticon::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Kind) -> Step)]
const fn ask(hwnd: Hwnd, kind: Kind) -> Step {
    Step::Send(Send { hwnd, message: WM_GETICON, wparam: Param::Value(kind.word()), lparam: Param::Value(0), check: Check::Icon { hwnd, kind } })
}

/// 題名の欄のための WM_GETICON (`kind`) に `answer` が返った後に送る段。
///
/// # 契約
/// - 拒む: 0 でない答えか、最後の種類なら `None`
/// - 後: 次の種類を尋ねる段。0 でない答えなら、次の WM_SETICON まで尋ねない印を付ける @test(sake::guests seticon::the_default_host_matches_windows) @test(sake::guests wizscroll::the_default_host_matches_windows)
/// - 変える: user
///
/// 篩型で絞らない: 答えはどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, Kind, u32) -> Option<Step>)]
pub(super) fn answered(user: &mut User, hwnd: Hwnd, kind: Kind, answer: u32) -> Option<Step> {
    if answer != 0 {
        if let Some(window) = user.windows.get_mut(hwnd) {
            window.icons.asked = true;
        }
        return None;
    }
    kind.next().map(|kind| ask(hwnd, kind))
}

/// プロセスで最初に題名の欄を用意する ([`Step::LoadCaption`]) か。
///
/// # 契約
/// - 拒む: なし
/// - 後: プロセスで最初の一度だけ真 (最後のエラーを 0 にする) @test(sake::guests ncactcap::the_default_host_matches_windows) @test(sake::guests setmenuerr::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
pub(super) const fn load_caption(user: &mut User) -> bool {
    !core::mem::replace(&mut user.local.caption_icons_loaded, true)
}

/// WM_GETICON の既定の処理。最後のエラーは変えない。
///
/// # 契約
/// - 拒む: ICON_SMALL・ICON_BIG・ICON_SMALL2 の他の種類なら `End`
/// - 後: 覚えの答え ([`Icons::get`])。クラスのアイコンは答えない (guest/menuicon.golden・seticon.golden) @test(sake::guests seticon::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (種類を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn get_icon(ctx: &Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let kind = Kind::of(wparam).ok_or(unsupported(api, User32Case::OtherGetIcon))?;
    Ok(Reply::Return(ctx.dll().window(handle.0).map(|window| window.icons.get(kind)).absent(Absent::NotFound, 0)))
}

/// WM_SETICON の既定の処理。小さいアイコンを作るときの最後のエラーは、元のアイコンの種類で決まる
/// ([`super::icons::copied`])。
///
/// # 契約
/// - 拒む: ICON_SMALL・ICON_BIG の他の種類か、見えるウィンドウの小さいアイコンを替えるか大きいアイコンを無くすか (Windows で測っていない)、[`super::icons::copied`] の拒むハンドルか、ハンドルが尽きれば `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 覚えを替え ([`Icons::set`])、前のその種類のアイコンを返す。作るなら新しいハンドルの小さいアイコンを覚え、元が標準のアイコンなら ERROR_INVALID_HANDLE、資源のアイコンなら 0 を最後のエラーにする。元がアイコンでなければ作らない。題名の欄が見えていて大きいアイコンが替われば、最後に WM_NCUAHDRAWCAPTION を送る @test(sake::guests iconvis::the_default_host_matches_windows) @test(sake::guests seticon::the_default_host_matches_windows) @test(sake::guests iconown::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを取った後で止まる
///
/// 篩型で絞らない: 語はどの値でも (種類を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn set_icon(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let kind = match Kind::of(wparam) {
        Some(Kind::Small) => Kind::Small,
        Some(Kind::Big) => Kind::Big,
        Some(Kind::SmallOrMade) | None => return Err(unsupported(api, User32Case::OtherSetIcon)),
    };
    let window = ctx.dll().window(handle.0).ok_or(state("アイコンを置くウィンドウが無い"))?;
    let (before, visible, captioned) = (window.icons, window.visible(), shown(window));
    let changed = before.get(kind) != lparam;
    if visible && changed {
        match kind {
            Kind::Big if lparam != 0 => {}
            Kind::Big => return Err(unsupported(api, User32Case::OtherSetIcon)),
            Kind::Small | Kind::SmallOrMade => return Err(unsupported(api, User32Case::SetIconOtherState)),
        }
    }
    let (icons, making) = before.set(kind == Kind::Big, NonZeroU32::new(lparam));
    let (icons, error) = match making {
        Making::Keep => (icons, None),
        Making::From(source) => match super::icons::copied(ctx.dll(), Hcursor(source.get())).map_err(|case| unsupported(api, case))? {
            Copied::Nothing => (icons, None),
            Copied::Made(error) => {
                let made = ctx.dll_mut().cursors.make_icon().and_then(|made| NonZeroU32::new(made.0));
                (icons.made(made.ok_or(unsupported(api, User32Case::CursorHandlesExhausted))?), error)
            }
        },
    };
    ctx.dll_mut().windows.get_mut(handle).ok_or(state("アイコンを置くウィンドウが無い"))?.icons = icons;
    let mut steps: Vec<Step> = error.map(Step::Error).into_iter().collect();
    if captioned && changed {
        steps.push(Step::Send(Send::values(handle, Words { message: WM_NCUAHDRAWCAPTION, wparam: ICON_CAPTION, lparam: 0 })));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(before.get(kind)))
}

/// WM_STYLECHANGED の既定の処理が送るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StyleAnswer {
    /// 何も送らない。
    Nothing,
    /// 題名の欄のアイコンを尋ねる ([`ask_icons`])。
    AskIcons,
    /// メニューの行の WM_UAHINITMENU を送る。
    InitMenu,
}

/// WM_STYLECHANGED の既定の処理が送るもの。様式 (GWL_STYLE) も拡張様式 (GWL_EXSTYLE) も、値が変わっても変わらなくても同じ:
/// 題名の欄とメニューがある、アイコンを尋ねた後のウィンドウはメニューの行の WM_UAHINITMENU (guest/fullwin.golden の style・exstyle)。
/// 様式から題名の欄を除いた、メニューのあるウィンドウも同じ (guest/fullpop.golden の style)。
/// 題名の欄があってメニューの無いウィンドウは、まだ尋ねていなければアイコンを尋ねる (guest/dxutwin.golden の restyle・
/// ownedform.golden の exstyle・dragaccept.golden の on。もう尋ねたウィンドウは guest/sdlwindow.golden の setstyle)。題名の欄もメニューも無いウィンドウの拡張様式は、変わっても
/// 何も送らない (guest/oncecapstyle.golden の bare)。題名の欄もメニューも無いウィンドウの様式は、変わったビットが
/// 全画面の装置の除くもの ([`REMOVED`](super::display::fullscreen::REMOVED)) の中だけなら何も送らない (guest/d3d8full.golden)。
///
/// # 契約
/// - 拒む: 様式と拡張様式の他の番号で値が変わるか、除いたのでない題名の欄の無いウィンドウの様式の、全画面の装置の除くもの以外のビットが変わるか、題名の欄が無くてメニューのあるウィンドウの拡張様式が変わるか、題名の欄があるか除いた、メニューのあるウィンドウがまだ尋ねていない (Windows で測っていない) ならその場合
/// - 後: 上の答え @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests oncecapstyle::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests d3d8full::the_default_host_matches_windows) @kani(user_style_change_asks)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
pub(super) const fn style_change_answer(index: u32, [old, new]: [u32; 2], captioned: bool, menu: bool, asked: bool) -> Result<StyleAnswer, User32Case> {
    let same = old == new;
    if index != GWL_EXSTYLE && index != GWL_STYLE {
        return if same { Ok(StyleAnswer::Nothing) } else { Err(User32Case::StyleChangedOtherIndex) };
    }
    // 様式から題名の欄を除いた直後も、除く前と同じ。
    let captioned = captioned || (menu && index == GWL_STYLE && old & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
    match (captioned, menu, asked) {
        (false, _, _) => if same || (!menu && (index == GWL_EXSTYLE || (old ^ new) & !super::display::fullscreen::REMOVED == 0)) { Ok(StyleAnswer::Nothing) } else { Err(User32Case::StyleChangedOtherWindow) },
        (true, true, false) => Err(User32Case::StyleChangedOtherWindow),
        (true, true, true) => Ok(StyleAnswer::InitMenu),
        (true, false, true) => Ok(StyleAnswer::Nothing),
        (true, false, false) => Ok(StyleAnswer::AskIcons),
    }
}

/// WM_STYLECHANGED の既定の処理: `lparam` の STYLESTRUCT を読み、[`style_change_answer`] の答えの段の列を始めて 0。
///
/// # 契約
/// - 拒む: [`style_change_answer`] の拒む形なら `End`
/// - 後: 上の答え。STYLESTRUCT を読めなければアクセス違反 @test(sake::guests dragaccept::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 尋ねた印を付けた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn style_changed(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let styles = match ctx.read_or_raise::<[u32; 2]>(Va::new(lparam))? {
        Ok(styles) => styles,
        Err(reply) => return Ok(reply),
    };
    let Some((style, menu, asked)) = ctx.dll().window(handle.0).map(|window| (window.style, window.menu.is_some(), window.icons.asked)) else {
        return Ok(Reply::Return(0));
    };
    let captioned = super::frame::captioned(style);
    let steps = match style_change_answer(wparam, styles, captioned, menu, asked).map_err(|case| sake::win::api::unsupported(api, case))? {
        StyleAnswer::Nothing => return Ok(Reply::Return(0)),
        StyleAnswer::AskIcons => vec![Step::AskIcons(handle)],
        StyleAnswer::InitMenu => vec![super::menu::init::init_step(handle)],
    };
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// DragAcceptFiles の拡張様式: `accept` なら WS_EX_ACCEPTFILES を立て、違えば下ろす。
///
/// # 契約
/// - 拒む: なし
/// - 後: 他のビットはそのままで WS_EX_ACCEPTFILES だけを `accept` にした様式 @kani(user_accept_files_style)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (1 ビットを替えるだけ)
pub(super) const fn accept_files_style(old: u32, accept: bool) -> u32 {
    if accept { old | WS_EX_ACCEPTFILES } else { old & !WS_EX_ACCEPTFILES }
}

/// DragAcceptFiles の user32 の側: 様式が変わらなくても WM_STYLECHANGING (GWL_EXSTYLE、前と後の拡張様式) を送り、
/// 拡張様式を替え、WM_STYLECHANGED を送る (Windows 実機 guest/dragaccept.golden)。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: ウィンドウが無ければ `None`。他は上の列を始める答え (返る値は 0) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, bool) -> Result<Option<Reply>, End>)]
pub fn accept_files(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, accept: bool) -> Result<Option<Reply>, End> {
    let at = ctx.at();
    let Some(old) = ctx.dll().window(hwnd).map(|window| window.ex_style) else {
        return Ok(None);
    };
    let handle = Hwnd(hwnd);
    let new = accept_files_style(old, accept);
    let send = |message| Step::Send(Send { hwnd: handle, message, wparam: Param::Value(GWL_EXSTYLE), lparam: Param::Style([old, new]), check: Check::Nothing });
    let steps = vec![send(WM_STYLECHANGING), Step::Effect(Effect::ExStyle { hwnd: handle, value: new }), send(WM_STYLECHANGED)];
    seq::run(ctx, at.thread, steps, Done::Value(0)).map(Some)
}
