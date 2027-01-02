//! 工場の方法のうち、窓とイベントに関わるもの: 画面の状態 (立体表示・隠れ) の知らせの登録と、窓との関係。
//!
//! 実機 (guest/dxgimore.golden・dxginotify.golden・d3d11swap.golden、CI の Windows): 知らせは登録した時に一度届く (イベントは立ち、
//! 窓には渡したメッセージが wParam・lParam とも 0 で積まれる)。登録の番号は工場と知らせの種類ごとに 1 からの空いた一番小さい数。
//! 同じ窓か同じイベントの二度目の登録は DXGI_ERROR_INVALID_CALL。

use sake_winapi::args::{ComObject, Flags, Hwnd, Param};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Kind;
use super::lookup::{self, missing};
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::watches::{Watch, Watches};

mod events;
mod registering;
pub use events::{EnqueueSetEvent, Setting};
pub use registering::{RegisterBudgetEvent, RegisterOcclusionEvent, RegisterOcclusionWindow, RegisterProtectionEvent, RegisterStereoEvent, RegisterStereoWindow};
#[cfg(test)]
mod tests;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// 知らせの登録と窓との関係の方法が見る、オブジェクトの表とゲストのメモリ。
pub struct Watching<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 窓とハンドルの持ち主への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// 窓があるか (あれば 1、無ければ 0)。
    Window(u32),
    /// ハンドルが何を指すか ([`NOTHING`]・[`EVENT`]・[`OTHER`])。
    Named(u32),
    /// 窓の持ち主の列へメッセージを積む (答えは 0)。
    Post {
        /// 窓。
        window: u32,
        /// メッセージ。
        message: u32,
    },
    /// イベントを立てる (答えは 0)。
    Raise(u32),
}

/// 開いていないハンドル。
pub const NOTHING: u32 = 0;
/// イベントのハンドル。
pub const EVENT: u32 = 1;
/// イベントでない物のハンドル。
pub const OTHER: u32 = 2;

impl Ask for Notice {
    type Reply = u32;
}

/// 面 `this` の、知らせ `watch` を登録する相手 (画面の知らせは工場、アダプタの知らせはアダプタ) の番号。
fn holder(objects: &Objects<Kind>, watch: Watch, this: ComObject) -> Result<Id, Halt> {
    match watch {
        Watch::Stereo | Watch::Occlusion => factory(objects, this),
        Watch::Protection | Watch::Budget => adapter(objects, this),
    }
}

/// 面 `this` のアダプタの番号。
fn adapter(objects: &Objects<Kind>, this: ComObject) -> Result<Id, Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    match lookup::object_of(objects, id)?.kind {
        Kind::Adapter { .. } => Ok(id),
        Kind::Factory { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) | Kind::Child(_) => Err(Halt::Refused(D3d11CoreCase::NotAdapter.into())),
    }
}

/// 面 `this` の工場の番号。
fn factory(objects: &Objects<Kind>, this: ComObject) -> Result<Id, Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    match lookup::object_of(objects, id)?.kind {
        Kind::Factory { .. } => Ok(id),
        Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) | Kind::Child(_) => Err(Halt::Refused(D3d11CoreCase::NotFactory.into())),
    }
}

/// 工場かアダプタ `id` の知らせの登録。
fn watches(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Watches, Halt> {
    match &mut objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Factory { watches, .. } | Kind::Adapter { watches, .. } => Ok(watches),
        Kind::Output | Kind::SwapChain(_) | Kind::Device(_) | Kind::Child(_) => Err(missing("知らせを登録できないオブジェクト")),
    }
}

/// 番号 `cookie` の `watch` の登録を消す。
fn unregister(state: Watching<'_>, watch: Watch, (this, cookie): (ComObject, Param)) -> Result<Answer, Halt> {
    let id = holder(state.objects, watch, this)?;
    watches(state.objects, id)?.remove(watch, cookie.0);
    Ok(Answer::new(0))
}

/// IDXGIFactory2::UnregisterStereoStatus。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: 番号の登録が無い (無い番号は何もしない) @test(sake_d3d11_core::object::watching::tests::a_cookie_is_free_again_after_unregistering) @test(sake::guests dxginotify::the_default_host_matches_windows)
///
/// # Errors
///
/// 工場でなければ `Halt`。
pub fn unregister_stereo(state: Watching<'_>, args: (ComObject, Param)) -> Result<Answer, Halt> {
    unregister(state, Watch::Stereo, args)
}

/// IDXGIFactory2::UnregisterOcclusionStatus。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: 番号の登録が無い (無い番号は何もしない) @test(sake_d3d11_core::object::watching::tests::a_cookie_is_free_again_after_unregistering) @test(sake::guests dxginotify::the_default_host_matches_windows)
///
/// # Errors
///
/// 工場でなければ `Halt`。
pub fn unregister_occlusion(state: Watching<'_>, args: (ComObject, Param)) -> Result<Answer, Halt> {
    unregister(state, Watch::Occlusion, args)
}

/// IDXGIAdapter3::UnregisterHardwareContentProtectionTeardownStatus。
///
/// # 契約
/// - 拒む: アダプタでない
/// - 後: 番号の登録が無い (無い番号は何もしない) @test(sake_d3d11_core::object::watching::tests::an_adapter_keeps_its_own_events) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでなければ `Halt`。
pub fn unregister_protection(state: Watching<'_>, args: (ComObject, Param)) -> Result<Answer, Halt> {
    unregister(state, Watch::Protection, args)
}

/// IDXGIAdapter3::UnregisterVideoMemoryBudgetChangeNotification。
///
/// # 契約
/// - 拒む: アダプタでない
/// - 後: 番号の登録が無い (無い番号は何もしない) @test(sake_d3d11_core::object::watching::tests::an_adapter_keeps_its_own_events) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
///
/// アダプタでなければ `Halt`。
pub fn unregister_budget(state: Watching<'_>, args: (ComObject, Param)) -> Result<Answer, Halt> {
    unregister(state, Watch::Budget, args)
}

/// IDXGIFactory::MakeWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でないか、窓が無い
/// - 後: DXGI_MWA_NO_WINDOW_CHANGES・NO_ALT_ENTER・NO_PRINT_SCREEN だけの旗は S_OK、他の旗は DXGI_ERROR_INVALID_CALL @test(sake_d3d11_core::object::watching::tests::only_the_three_flags_associate) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct MakeWindowAssociation;

impl Operation for MakeWindowAssociation {
    type Args = (ComObject, Hwnd, Flags);
    type State<'a> = Watching<'a>;
    type Ask = Notice;
    type Next = u32;

    fn start(state: Watching<'_>, (this, window, flags): Self::Args) -> Result<Step<Notice, u32>, Halt> {
        factory(state.objects, this)?;
        Ok(Step::Ask(Notice::Window(window.0), flags.0))
    }

    fn resume(_: Watching<'_>, flags: u32, found: u32) -> Result<Step<Notice, u32>, Halt> {
        if found == 0 {
            return Err(Halt::Refused(D3d11CoreCase::ChainWindow.into()));
        }
        Ok(Step::Done(Answer::new(if flags & !7 == 0 { 0 } else { INVALID_CALL })))
    }
}
