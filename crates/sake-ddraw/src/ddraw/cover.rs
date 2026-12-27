//! 排他の協調レベルと表示モードの切り替えの手 ([`sake_ddraw_core::cover`]) を、user32 の入口を順に呼んで行う。

use sake_ddraw_core::cover::{Extent, Move};
use sake_save::Save;
use sake::win::api::Dll;
use sake::end::End;
use sake::run::Screen;
use sake::win::{Reply, WinError};
use sake::win::args::Hwnd;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;

use sake::win::args::{ComObject, Flags};
use sake::win::api::unsupported;
use sake::win::leaf::Continues;
use sake_ddraw_core::cover::{Change, moves};
use sake_num::{Absent, OrAbsent as _};

use super::api::{CO_E_NOTINITIALIZED, DD_OK, DDSCL_EXCLUSIVE, DDSCL_FULLSCREEN, DDSCL_NORMAL, device_mut, not_initialized};
use super::cases::DdrawCase;
use super::refs::{ANY_RELEASE, core_of, counted, drop_ref};
use super::screen::HOME_BITS;
use super::search;
use super::Kind;
use crate::ddraw::Ddraw;

/// SetWindowPos の HWND_TOPMOST。
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
/// SetWindowPos の HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;

/// 切り替えの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Covering {
    /// 協調レベルのウィンドウ。無ければ画面の手だけを行う。
    #[save(1)]
    pub(super) window: Option<u32>,
    /// 残りの手。
    #[save(2)]
    pub(super) rest: Vec<Move>,
    /// 全て終えたときの答え。
    #[save(3)]
    pub(super) result: u32,
    /// 手を一つでも行ったか。
    #[save(4)]
    pub(super) moved: bool,
}

/// ゲストから戻ったときの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 面の列挙。
    #[save(1)]
    Walk(#[save(1)] search::Walk),
    /// 画面とウィンドウの切り替え。
    #[save(2)]
    Cover(#[save(1)] Covering),
}

impl Continues for Ddraw {
    fn returned(ctx: &mut Ctx<'_, '_, Ddraw>, next: Next, result: u32, _contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Walk(walk) => search::enum_surfaces_returned(ctx, walk, result),
            Next::Cover(covering) => step(ctx, covering),
        }
    }
}

/// 本体の協調レベルのウィンドウを覚えて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
pub(super) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetCooperativeLevel";
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    // 実機: DDSCL_NORMAL と DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN はどちらも受け付け、何度でも決め直せる。
    let exclusive = match flags.0 {
        DDSCL_NORMAL => false,
        f if f == DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN => true,
        _ => return Err(unsupported(API, DdrawCase::OtherCooperativeLevel)),
    };
    // 実機: DDSCL_NORMAL なら hWnd は NULL でよい (ddpal.golden)。
    if hwnd.0 != 0 && super::needs::window_of(ctx, Hwnd(hwnd.0)).is_none() {
        return Err(unsupported(API, DdrawCase::NotWindow));
    }
    if hwnd.0 == 0 && exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveNullWindow));
    }
    let (width, height) = super::needs::screen_size(ctx);
    let device = device_mut(ctx.dll_mut(), API, this.0)?;
    let (was, level) = (device.exclusive, device.level.filter(|window| window.0 != 0));
    device.level = Some(Hwnd(hwnd.0));
    device.exclusive = exclusive;
    let window = Some(hwnd.0).filter(|window| *window != 0).or(level.map(|window| window.0));
    let screen = Extent { width: width.cast_unsigned(), height: height.cast_unsigned() };
    let rest = match (was, exclusive) {
        (_, true) => moves(Change::Exclusive { screen }),
        (true, false) => moves(Change::Normal),
        (false, false) => Vec::new(),
    };
    step(ctx, Covering { window, rest, result: DD_OK, moved: false })
}

/// 参照を一つ減らし、残りの数を返す。どの版の参照も尽きれば壊す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    let Some(object) = ctx.dll().objects.get(&this.0) else { return Err(unsupported(ANY_RELEASE, DdrawCase::NotDirectDrawObject)) };
    // ほかの版の参照で生きている面の、参照の尽きた版の Release は 0 を返すだけ (guest/d3d6part.golden の swaps の終わり)。
    if object.refs == 0 && matches!(object.kind, Kind::SurfaceFace { .. }) {
        return Ok(Reply::Return(0));
    }
    // 表示モードを替えた本体が消えれば、画面の大きさを戻して知らせる (ウィンドウはそのまま。guest/ddwindow.golden の release)。
    let core = core_of(ctx.dll(), counted(ctx.dll(), this.0));
    let before = match ctx.dll().objects.get(&core).map(|object| &object.kind) {
        Some(Kind::Device(device)) => device.display.before,
        _ => None,
    };
    let left = drop_ref(ctx, this.0)?;
    let restored = before.filter(|_| !ctx.dll().objects.contains_key(&core));
    let rest = restored.map(|screen| moves(Change::Mode { exclusive: false, screen, bits: HOME_BITS })).absent(Absent::Unset, Vec::new());
    if !rest.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    step(ctx, Covering { window: None, rest, result: left, moved: false })
}

/// 画面の大きさ `extent` を、sake の画面がとれる大きさなら返す。
pub(super) fn screen_of(extent: Extent) -> bool {
    Screen::sized(sake_raster::geom::Size { width: extent.width, height: extent.height }).is_some()
}

/// 次の手の user32 の入口を呼ぶ。残りが無ければ答えを返す。
///
/// # 契約
/// - 拒む: user32 の入口を引けないか、入口が拒めば `End`
/// - 後: ウィンドウの無いウィンドウの手は飛ばし、残りの先頭を呼んで残りを続きにする @test(sake::guests ddwindow::the_default_host_matches_windows)
pub(super) fn step(ctx: &mut Ctx<'_, '_, Ddraw>, mut covering: Covering) -> Result<Reply, End> {
    // ウィンドウへの手は、見えるウィンドウだけに行う (隠れたウィンドウの動きは guest/ddwindow.c の測る範囲に無い)。
    let window = covering.window.filter(|window| super::needs::window_of(ctx, Hwnd(*window)).is_some_and(sake_user32::Window::visible));
    while !covering.rest.is_empty() {
        let (name, args) = match (covering.rest.remove(0), window) {
            (Move::Switch(screen), _) => ("sake::ScreenSwitch", vec![screen.width, screen.height]),
            (Move::Announce(screen, bits), _) => ("sake::ScreenAnnounce", vec![screen.width, screen.height, bits]),
            (Move::Cover(screen), Some(window)) => ("sake::Spread", vec![window, screen.width, screen.height]),
            (Move::Front, Some(window)) => ("sake::Topmost", vec![window, HWND_TOPMOST]),
            (Move::Back, Some(window)) => ("sake::Topmost", vec![window, HWND_NOTOPMOST]),
            (Move::Cover(_) | Move::Front | Move::Back, None) => continue,
        };
        let target = ctx.entry_address(Dll::User32, name)?;
        covering.moved = true;
        let next = Next::Cover(covering);
        return Ok(leaf::call(ctx, target, args.into_iter().map(Arg::Value).collect(), &next));
    }
    // 実機: 切り替えた呼び出しの後の最後のエラーは 0 (guest/ddwindow.golden)。
    if covering.moved {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(covering.result))
}
