//! ウィンドウのアイコン (WM_SETICON・WM_GETICON の既定の処理) と、クラスの小さいアイコン。
//!
//! Windows 実機で測った規則:
//! - 大きいアイコン (guest/delphiapp.golden・menuicon.golden・iconvis.golden): WM_SETICON は前のアイコン (無ければ 0) を返し、替わるときだけ
//!   最後のエラーを ERROR_INVALID_HANDLE にして、題名の欄が見えていれば WM_NCUAHDRAWCAPTION を送る。替えた隠れたウィンドウを NULL に
//!   戻すときは最後のエラーを変えない (guest/vclform.golden の main.seticon.null)。何も替えていなければ、クラスの
//!   アイコンがあっても ICON_SMALL2 の WM_GETICON は 0。
//! - 大きいアイコンだけを替えたウィンドウの ICON_SMALL2 (guest/qlieform.golden): 大きいアイコンから作った、ウィンドウごとの小さいアイコンの
//!   ハンドル。大きいアイコンを替えた後は、次に枠を描くときに題名の欄のアイコンを尋ね直す。
//! - 小さいアイコン (guest/bgiwin.golden): WM_SETICON は前のアイコン (無ければ 0) を返し、最後のエラーを変えない。WM_GETICON は
//!   ICON_SMALL でも ICON_SMALL2 でも、替えた小さいアイコンを返す。
//! - クラスの小さいアイコン (guest/ownerr.golden): 渡していなければ、題名の欄のある最初のウィンドウがクラスのアイコンから作る。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

use super::cursor::Hcursor;
use super::defproc::{ICON_BIG, ICON_CAPTION, ICON_SMALL, ICON_SMALL2, WM_GETICON, WM_NCUAHDRAWCAPTION};
use super::seq::{self, Done, Send, Step};
use super::{Hwnd, User};

#[cfg(kani)]
mod proofs;

/// WM_GETICON の答えのアイコン ([`WindowIcons::answer`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// 替えたアイコンのハンドル (替えていなければ 0)。
    Set(u32),
    /// 大きいアイコンから作った、ウィンドウごとの小さいアイコン ([`super::cursor::Cursors::derived_icon`])。
    Derived,
}

/// WM_SETICON で替えたウィンドウのアイコン (替えていなければ 0)。中身を読むのは [`WindowIcons::answer`] だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowIcons {
    /// ICON_BIG。
    big: u32,
    /// ICON_SMALL。
    small: u32,
}

impl WindowIcons {
    /// 作ったばかりのウィンドウ: どちらも替えていない。
    pub(super) const NONE: WindowIcons = WindowIcons { big: 0, small: 0 };

    /// `kind` の WM_GETICON の答え。
    ///
    /// # 契約
    /// - 拒む: 小さいアイコンだけを替えた後の ICON_BIG (Windows で測っていない)、他の種類なら、その場合 @kani(user_icon_answers)
    /// - 後: ICON_BIG は大きいアイコン、ICON_SMALL と ICON_SMALL2 は小さいアイコン (替えていなければ 0)。大きいアイコンだけを替えたウィンドウの ICON_SMALL2 は大きいアイコンから作ったもの @test(sake::guests qlieform::the_default_host_matches_windows) @kani(user_icon_answers) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Result<Answer, User32Case>)]
    pub(super) const fn answer(self, kind: u32) -> Result<Answer, User32Case> {
        match kind {
            ICON_BIG if self.big == 0 && self.small != 0 => Err(User32Case::BigIconFromSetSmallIcon),
            ICON_BIG => Ok(Answer::Set(self.big)),
            ICON_SMALL2 if self.big != 0 && self.small == 0 => Ok(Answer::Derived),
            ICON_SMALL | ICON_SMALL2 => Ok(Answer::Set(self.small)),
            _ => Err(User32Case::OtherGetIcon),
        }
    }

    /// `kind` の WM_SETICON: `icon` に替えた後のアイコンと、前のアイコン。
    ///
    /// # 契約
    /// - 拒む: 小さいアイコンか、替えていないか見えるウィンドウの大きいアイコンを NULL にするもの、ICON_BIG と ICON_SMALL の他の種類、もう一方の大きさを替えた後、見えるウィンドウ (`visible`) の小さいアイコン (Windows で測っていない) なら、その場合 @kani(user_icon_replaced)
    /// - 後: その大きさだけを `icon` に替えたものと、その大きさの前のアイコン (無ければ 0) @kani(user_icon_replaced) @test(sake::guests bgiwin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類とハンドルはどの値でも (比べて写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32, bool) -> Result<(WindowIcons, u32), User32Case>)]
    pub(super) const fn replaced(self, kind: u32, icon: u32, visible: bool) -> Result<(WindowIcons, u32), User32Case> {
        match kind {
            ICON_BIG if icon == 0 && (self.big == 0 || visible) => Err(User32Case::OtherSetIcon),
            ICON_SMALL if icon == 0 => Err(User32Case::OtherSetIcon),
            ICON_BIG if self.small != 0 => Err(User32Case::SetIconOtherState),
            ICON_BIG => Ok((WindowIcons { big: icon, small: self.small }, self.big)),
            ICON_SMALL if self.big != 0 || visible => Err(User32Case::SetIconOtherState),
            ICON_SMALL => Ok((WindowIcons { big: self.big, small: icon }, self.small)),
            _ => Err(User32Case::OtherSetIcon),
        }
    }
}

/// クラスの小さいアイコン (WNDCLASSEX の hIconSm)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmallIcon {
    /// 渡していない (WNDCLASSA の登録にはこの欄が無い)。
    Absent,
    /// 登録か SetClassLong で渡したハンドル。
    Given(u32),
    /// 渡さなかったので、最初のウィンドウを作るときに、クラスの資源のアイコンから作った。
    Made,
}

impl SmallIcon {
    /// 登録の欄 hIconSm の `handle`。
    ///
    /// # 契約
    /// - 後: NULL なら `Absent`、他はそのハンドルの `Given` @kani(user_class_small_icon)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (0 と比べるだけ)
    #[flux_rs::spec(fn(u32) -> SmallIcon)]
    pub(super) const fn registered(handle: u32) -> SmallIcon {
        if handle == 0 { SmallIcon::Absent } else { SmallIcon::Given(handle) }
    }

    /// 大きいアイコンを `old` から `new` (種類 `icon`) に替えた後の小さいアイコンと、最後のエラー (変えなければ `None`)。
    ///
    /// # 契約
    /// - 後: 渡した小さいアイコンがあるか、同じアイコンなら何も変えない。他は [`ClassIcon::made`] @kani(user_class_icon_replaced) @test(sake::guests classicon::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32, ClassIcon) -> (SmallIcon, Option<WinError>))]
    pub(super) const fn after_big(self, old: u32, new: u32, icon: ClassIcon) -> (SmallIcon, Option<WinError>) {
        match self {
            SmallIcon::Absent | SmallIcon::Made if old != new => icon.made(),
            SmallIcon::Absent | SmallIcon::Made | SmallIcon::Given(_) => (self, None),
        }
    }

    /// 小さいアイコンを `new` に替えた後の小さいアイコンと、最後のエラー (変えなければ `None`)。`icon` は大きいアイコンの種類。
    ///
    /// # 契約
    /// - 後: NULL でなければ `Given` で何も書かない。NULL なら [`ClassIcon::made`] @kani(user_class_icon_replaced) @test(sake::guests classicon::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (0 と比べるだけ)
    #[flux_rs::spec(fn(u32, ClassIcon) -> (SmallIcon, Option<WinError>))]
    pub(super) const fn replaced(new: u32, icon: ClassIcon) -> (SmallIcon, Option<WinError>) {
        if new == 0 { icon.made() } else { (SmallIcon::Given(new), None) }
    }
}

/// クラスのアイコンの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassIcon {
    /// 無い。
    None,
    /// Windows の共有のアイコン (LoadIconA(NULL, ..)。guest/iconerr・delphiapp.golden) か、同じに働く ExtractIconA のアイコン (guest/dxutwin.golden)。
    System,
    /// モジュールの資源の共有のアイコン。
    Resource,
}

impl ClassIcon {
    /// このアイコンから作る小さいアイコンと、作る呼び出しの最後のエラー (作らなければ `None`)。
    ///
    /// # 契約
    /// - 後: アイコンが無ければ作らない。`System` は ERROR_INVALID_HANDLE、資源のアイコンは 0 にする @kani(user_class_icon_replaced) @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests classlong::the_default_host_matches_windows)
    const fn made(self) -> (SmallIcon, Option<WinError>) {
        match self {
            ClassIcon::None => (SmallIcon::Absent, None),
            ClassIcon::System => (SmallIcon::Made, Some(WinError::INVALID_HANDLE)),
            ClassIcon::Resource => (SmallIcon::Made, Some(WinError::SUCCESS)),
        }
    }
}

/// クラスのアイコンのハンドル `handle` の種類。
///
/// # 契約
/// - 拒む: Windows の共有のアイコン・ExtractIconA・モジュールの資源のどれでもないアイコンは `Unsupported` (Windows で測っていない)
/// - 後: 0 なら `None`、Windows の共有のアイコンか ExtractIconA のアイコンは `System`、モジュールの資源のアイコンは `Resource` @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests iconerr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<ClassIcon, End>)]
pub(super) fn class_icon(ctx: &Ctx<'_, '_, User>, api: &'static str, handle: u32) -> Result<ClassIcon, End> {
    let handle = Hcursor(handle);
    if handle.0 == 0 {
        Ok(ClassIcon::None)
    } else if super::icons::shared_icon(handle).is_some() || ctx.dll().cursors.is_extracted(handle) {
        Ok(ClassIcon::System)
    } else if super::rescursor::is_loaded_icon(ctx.dll(), handle) {
        Ok(ClassIcon::Resource)
    } else {
        Err(unsupported(api, User32Case::UnmeasuredClassIcon))
    }
}

/// ウィンドウを作るときに、クラスのアイコンのために最初のメッセージの前に書く最後のエラーと、作った後のクラスの小さいアイコン。
///
/// Windows 実機: クラスに小さいアイコンが無ければクラスのアイコンから作る。資源のアイコンでは、題名の欄の有無によらずクラスで最初の
/// 一度だけ作って最後のエラーを 0 にする (guest/classicon.golden の Untouched、guest/ownerr.golden の icon・all、guest/iconerr.golden の first・second)。
/// Windows の共有のアイコンのクラスの最初のウィンドウ (`used` が偽。重なるウィンドウもポップアップも子も) は ERROR_INVALID_HANDLE にする
/// (guest/iconerr・iconadjust・ownedpop・classicon.golden)。
///
/// # 契約
/// - 後: 上の答え (書かなければ `None`)。資源のアイコンは一度だけ小さいアイコンを作り、他は何も変えない @kani(user_class_small_icon) @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests ownerr::the_default_host_matches_windows) @test(sake::guests iconerr::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(ClassIcon, SmallIcon, bool) -> (Option<WinError>, SmallIcon))]
pub(super) const fn class_icon_error(icon: ClassIcon, small: SmallIcon, used: bool) -> (Option<WinError>, SmallIcon) {
    match (icon, small) {
        (ClassIcon::System, _) if !used => (Some(WinError::INVALID_HANDLE), small),
        (ClassIcon::Resource, SmallIcon::Absent) => (Some(WinError::SUCCESS), SmallIcon::Made),
        (ClassIcon::System | ClassIcon::Resource | ClassIcon::None, _) => (None, small),
    }
}

/// クラス `atom` のウィンドウを作るときに、そのアイコンのために書く最後のエラー ([`class_icon_error`])。クラスの小さいアイコンを作ったことも覚える。
///
/// # 契約
/// - 拒む: 測っていないクラスのアイコンなら `End`。クラスが無ければ内部の不変条件の違反
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::guests classicon::the_default_host_matches_windows) @test(sake::guests iconerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: アトムはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u16, bool) -> Result<Option<WinError>, End>)]
pub(super) fn icon_entry(ctx: &mut Ctx<'_, '_, User>, api: &'static str, atom: u16, used: bool) -> Result<Option<WinError>, End> {
    let (handle, small) = ctx.dll().local.classes.get(&atom).map(|class| (class.icon, class.icon_small)).ok_or(state("作るウィンドウのクラスが無い"))?;
    let (error, small) = class_icon_error(class_icon(ctx, api, handle)?, small, used);
    if let Some(class) = ctx.dll_mut().local.classes.get_mut(&atom) {
        class.icon_small = small;
    }
    Ok(error)
}

/// CreateWindowEx が最初のメッセージの前に書く最後のエラー: クラス `atom` のアイコンのもの ([`icon_entry`]) の後で、
/// プロセスで最初の GetSystemMetrics の準備を共にし、まだなら 0 にする (Windows 実機 guest/createerr・iconfirst・iconadjust・
/// oncepopup・onceadjust・oncemetrics.golden)。
///
/// # 契約
/// - 拒む: 測っていないクラスのアイコン、[`super::frame::MetricsOnce::first`] の拒むものなら `End`。クラスが無ければ内部の不変条件の違反
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::guests iconerr::the_default_host_matches_windows) @test(sake::guests iconfirst::the_default_host_matches_windows) @test(sake::guests iconadjust::the_default_host_matches_windows) @test(sake::guests oncepopup::the_default_host_matches_windows) @test(sake::guests ownerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GetSystemMetrics の準備が拒まれる
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u16, bool) -> Result<Option<WinError>, End>)]
pub(super) fn entry_error(ctx: &mut Ctx<'_, '_, User>, api: &'static str, atom: u16, used: bool) -> Result<Option<WinError>, End> {
    let error = icon_entry(ctx, api, atom, used)?;
    Ok(if ctx.dll_mut().local.metrics.first(api)? { Some(WinError::SUCCESS) } else { error })
}

/// WM_SETICON・WM_GETICON の既定の処理。
///
/// # 契約
/// - 前: `message` は WM_SETICON か WM_GETICON @caller
/// - 拒む: [`WindowIcons::answer`]・[`WindowIcons::replaced`] の拒む形なら `End`。ハンドルが尽きれば `Limit(Objects)`。WM_SETICON のウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_GETICON は [`WindowIcons::answer`]。WM_SETICON は替えて前のアイコンを返す。小さいアイコンと、同じ大きいアイコンでは最後のエラーを変えない。大きいアイコンが NULL になれば最後のエラーを変えず、他のアイコンに替われば ERROR_INVALID_HANDLE にし、題名の欄が見えていれば WM_NCUAHDRAWCAPTION を送り、次に枠を描くときに題名の欄のアイコンを尋ね直す @test(sake::guests iconvis::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests vclform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書くか列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn icon_message(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, message: u32, [kind, icon]: [u32; 2]) -> Result<Reply, End> {
    if message == WM_GETICON {
        let icons = ctx.dll().window(handle.0).map_or(WindowIcons::NONE, |window| window.icons);
        return match icons.answer(kind).map_err(|case| unsupported(api, case))? {
            Answer::Set(icon) => Ok(Reply::Return(icon)),
            Answer::Derived => Ok(Reply::Return(ctx.dll_mut().cursors.derived_icon(handle).ok_or(End::Limit(kome::Resource::Objects))?.0)),
        };
    }
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    let (icons, old) = window.icons.replaced(kind, icon, window.visible).map_err(|case| unsupported(api, case))?;
    let changed = icons != window.icons;
    window.icons = icons;
    if kind != ICON_BIG || !changed {
        return Ok(Reply::Return(old));
    }
    window.caption_icons_asked = false;
    let captioned = super::caption::shown(window);
    ctx.dll_mut().cursors.forget_derived_icon(handle);
    if icon == 0 {
        return Ok(Reply::Return(old));
    }
    if !captioned {
        return ctx.fail(WinError::INVALID_HANDLE, old);
    }
    let steps = vec![Step::Error(WinError::INVALID_HANDLE), Step::Send(Send::values(handle, WM_NCUAHDRAWCAPTION, ICON_CAPTION, 0))];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(old))
}
