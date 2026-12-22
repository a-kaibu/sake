//! クラスの小さいアイコン。
//!
//! Windows 実機で測った規則 (guest/ownerr.golden): 渡していなければ、題名の欄のある最初のウィンドウがクラスのアイコンから作る。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

use super::cursor::Hcursor;
use super::User;

#[cfg(kani)]
mod proofs;

/// クラスの小さいアイコン (WNDCLASSEX の hIconSm)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmallIcon {
    /// 渡していない (WNDCLASSA の登録にはこの欄が無い)。
    Absent,
    /// 登録で渡した。
    Given,
    /// 渡さなかったので、題名の欄のある最初のウィンドウを作るときに、クラスの資源のアイコンから作った。
    Made,
}

impl SmallIcon {
    /// 登録の欄 hIconSm の `handle`。
    ///
    /// # 契約
    /// - 後: NULL なら `Absent`、他は `Given` @kani(user_class_small_icon)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (0 と比べるだけ)
    #[flux_rs::spec(fn(u32) -> SmallIcon)]
    pub(super) const fn registered(handle: u32) -> SmallIcon {
        if handle == 0 { SmallIcon::Absent } else { SmallIcon::Given }
    }
}

/// クラスのアイコンの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassIcon {
    /// 無い。
    None,
    /// システムの IDI_APPLICATION か、同じに働く ExtractIconA のアイコン (guest/dxutwin.golden)。
    System,
    /// モジュールの資源の共有のアイコン。
    Resource,
}

/// ウィンドウを作るときに、クラスのアイコンのために最初のメッセージの前に書く最後のエラーと、作った後のクラスの小さいアイコン。
///
/// Windows 実機: 題名の欄のあるウィンドウは、クラスに小さいアイコンが無ければクラスのアイコンから作る。資源のアイコンでは
/// クラスで最初の一度だけ作って最後のエラーを 0 にする (guest/ownerr.golden の icon・all、guest/iconerr.golden の first・second)。
/// IDI_APPLICATION のクラスの最初のウィンドウ (`used` が偽。重なるウィンドウもポップアップも) は ERROR_INVALID_HANDLE にする
/// (guest/iconerr.golden・iconadjust.golden・ownedpop.golden)。
///
/// # 契約
/// - 後: 上の答え (書かなければ `None`)。IDI_APPLICATION の他のクラスは、題名の欄の無いウィンドウでは何も変えない @kani(user_class_small_icon) @test(sake::guests ownerr::the_default_host_matches_windows) @test(sake::guests iconerr::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(ClassIcon, SmallIcon, bool, bool) -> (Option<WinError>, SmallIcon))]
pub(super) const fn class_icon_error(icon: ClassIcon, small: SmallIcon, captioned: bool, used: bool) -> (Option<WinError>, SmallIcon) {
    match (icon, small) {
        (ClassIcon::System, _) if !used => (Some(WinError::INVALID_HANDLE), small),
        (ClassIcon::Resource, SmallIcon::Absent) if captioned => (Some(WinError::SUCCESS), SmallIcon::Made),
        (ClassIcon::System | ClassIcon::Resource | ClassIcon::None, _) => (None, small),
    }
}

/// CreateWindowEx が最初のメッセージの前に書く最後のエラー: クラス `atom` のアイコンのもの ([`class_icon_error`]) の後で、
/// プロセスで最初の GetSystemMetrics の準備を共にし、まだなら 0 にする (Windows 実機 guest/createerr・iconfirst・iconadjust・
/// oncepopup・onceadjust・oncemetrics.golden)。クラスの小さいアイコンを作ったことも覚える。
///
/// # 契約
/// - 拒む: 測っていないクラスのアイコン、[`super::frame::MetricsOnce::first`] の拒むものなら `End`。クラスが無ければ内部の不変条件の違反
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::guests iconerr::the_default_host_matches_windows) @test(sake::guests iconfirst::the_default_host_matches_windows) @test(sake::guests iconadjust::the_default_host_matches_windows) @test(sake::guests oncepopup::the_default_host_matches_windows) @test(sake::guests ownerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u16, u32, bool) -> Result<Option<WinError>, End>)]
pub(super) fn entry_error(ctx: &mut Ctx<'_, '_, User>, api: &'static str, atom: u16, style: u32, used: bool) -> Result<Option<WinError>, End> {
    let (handle, small) = ctx.dll().local.classes.get(&atom).map(|class| (Hcursor(class.icon), class.icon_small)).ok_or(state("作るウィンドウのクラスが無い"))?;
    let icon = if handle.0 == 0 {
        ClassIcon::None
    } else if super::icons::shared_icon(handle) == Some(IDI_APPLICATION) || ctx.dll().cursors.is_extracted(handle) {
        ClassIcon::System
    } else if super::rescursor::is_loaded_icon(ctx.dll(), handle) {
        ClassIcon::Resource
    } else {
        return Err(unsupported(api, User32Case::UnmeasuredClassIcon));
    };
    let captioned = style & super::frame::WS_CAPTION == super::frame::WS_CAPTION;
    let prepared = ctx.dll_mut().local.metrics.first(api)?;
    let (error, small) = class_icon_error(icon, small, captioned, used);
    if let Some(class) = ctx.dll_mut().local.classes.get_mut(&atom) {
        class.icon_small = small;
    }
    Ok(if prepared { Some(WinError::SUCCESS) } else { error })
}

/// IDI_APPLICATION。
const IDI_APPLICATION: u32 = 32512;
