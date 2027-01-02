//! SetCooperativeLevel・SetDisplayMode・RestoreDisplayMode。

use sake_raster::geom::Size;
use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Flags, Hwnd, Number};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::Halt;

use super::{Check, Covering, Initial, Looked, Switch, Switching};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CO_E_NOTINITIALIZED, DD_OK, E_INVALIDARG, E_NOTIMPL};
use crate::directdraw::mode::{Shown, chosen_rate};
use crate::cover::{Change, HOME_BITS, moves};
use crate::release::Free;

/// 参照機の表示モードの表 (ddenum.golden) — 幅・高さ・深さ。全部 32 ビット。
pub const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 32),
    (720, 480, 32),
    (720, 576, 32),
    (800, 600, 32),
    (1024, 768, 32),
    (1152, 864, 32),
    (1176, 664, 32),
    (1280, 720, 32),
    (1280, 768, 32),
    (1280, 800, 32),
    (1280, 960, 32),
    (1280, 1024, 32),
    (1360, 768, 32),
    (1366, 768, 32),
    (1440, 1080, 32),
    (1600, 900, 32),
    (1600, 1024, 32),
    (1600, 1200, 32),
    (1680, 1050, 32),
    (1920, 1080, 32),
    (1920, 1200, 32),
    (1920, 1440, 32),
    (2560, 1440, 32),
    (1440, 900, 32),
    (1280, 1440, 32),];

/// DDSCL_NORMAL。
pub const DDSCL_NORMAL: u32 = 0x8;
/// DDSCL_EXCLUSIVE。
pub const DDSCL_EXCLUSIVE: u32 = 0x10;
/// DDSCL_FULLSCREEN。
pub const DDSCL_FULLSCREEN: u32 = 0x1;

/// IDirectDraw の SetCooperativeLevel: ウィンドウと協調レベルを覚えて DD_OK。
pub struct Cooperative;

impl Switching for Cooperative {
    type Args = (ComObject, Hwnd, Flags);
    type Kept = (u32, Hwnd, bool);

    fn check(state: Surfaces<'_>, (this, hwnd, flags): Self::Args) -> Result<Check<Self::Kept>, Halt> {
        if state.table.uninitialized(this.0) {
            return Ok(Check::Done(CO_E_NOTINITIALIZED));
        }
        // 実機: DDSCL_NORMAL と DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN はどちらも受け付け、何度でも決め直せる。
        let exclusive = match flags.0 {
            DDSCL_NORMAL => false,
            flags if flags == DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN => true,
            _other => return Err(Halt::Refused(DdrawCase::OtherCooperativeLevel.into())),
        };
        let window = Some(hwnd.0).filter(|window| *window != 0);
        Ok(Check::Look { window, size: None, kept: (this.0, hwnd, exclusive) })
    }

    fn switch(state: Surfaces<'_>, (this, hwnd, exclusive): Self::Kept, looked: Looked, _: &mut Vec<Free>) -> Result<Covering, Halt> {
        // 実機: DDSCL_NORMAL なら hWnd は NULL でよい (ddpal.golden)。
        if hwnd.0 != 0 && !looked.window {
            return Err(Halt::Refused(DdrawCase::NotWindow.into()));
        }
        if hwnd.0 == 0 && exclusive {
            return Err(Halt::Refused(DdrawCase::ExclusiveNullWindow.into()));
        }
        let device = state.table.directdraw_mut(this)?;
        let (was, level) = (device.exclusive, device.level.filter(|window| window.0 != 0));
        device.level = Some(hwnd);
        device.exclusive = exclusive;
        let window = Some(hwnd.0).filter(|window| *window != 0).or_else(|| level.map(|window| window.0));
        let rest = match (was, exclusive) {
            (_, true) => moves(Change::Exclusive { screen: looked.screen }),
            (true, false) => moves(Change::Normal),
            (false, false) => Vec::new(),
        };
        Ok(Covering::new(window, rest, DD_OK, Initial::Keep))
    }
}

/// 表示の層が参照している主面の参照を手放す。
fn unhold(state: &mut Surfaces<'_>, this: u32, freed: &mut Vec<Free>) -> Result<(), Halt> {
    let held = state.table.directdraw_mut(this)?.display.held.take();
    if let Some(front) = held.filter(|front| state.table.objects.contains_key(front)) {
        state.table.release(ComObject(front), 1, freed)?;
    }
    Ok(())
}

/// SetDisplayMode の引数を確かめる。
fn check_mode(state: &Surfaces<'_>, this: ComObject, (width, height, bpp): (u32, u32, u32), (refresh, flags): (Number, Flags)) -> Result<Check<(u32, Shown)>, Halt> {
    state.table.directdraw(this.0)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags.0 & !1 != 0 {
        return Ok(Check::Done(E_INVALIDARG));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (sdm-w0/h0/bpp0/bpp12/huge/bogus)。列挙するのは 32 ビットだけでも、8 と 16 ビットは決まる (ddfull.golden)。
    let listed = MODES.contains(&(width, height, 32)) && matches!(bpp, 8 | 16 | 32);
    // 実機: 0 と 1 は既定の周波数、列挙しない周波数はモードと同じ E_NOTIMPL で、モードは変わらない (ddhertz.golden)。
    let Some(rate) = chosen_rate(refresh.0).filter(|_| listed) else { return Ok(Check::Done(E_NOTIMPL)) };
    Ok(Check::Look { window: None, size: Some(Size { width, height }), kept: (this.0, Shown { mode: (width, height, bpp), rate }) })
}

/// 表示モードを決めて、画面を切り替える手。
fn switch_mode(mut state: Surfaces<'_>, (this, shown): (u32, Shown), looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
    unhold(&mut state, this, freed)?;
    let device = state.table.directdraw_mut(this)?;
    let (width, height, bpp) = shown.mode;
    device.display.mode = Some(shown);
    device.display.before.get_or_insert(looked.screen);
    let (window, exclusive) = (device.level.map(|hwnd| hwnd.0), device.exclusive);
    // 実機: 16 ビットの表示モードは、最後のエラーを ERROR_ACCESS_DENIED にしてから知らせる (guest/ddwindow.golden)。
    let initial = if bpp == 16 { Initial::Denied } else { Initial::Clear };
    let change = Change::Mode { exclusive, screen: Size { width, height }, bits: bpp };
    let rest = if looked.fits { moves(change) } else { Vec::new() };
    Ok(Covering::new(window.filter(|_| exclusive), rest, DD_OK, initial))
}

/// SetDisplayMode の引数の組。
pub trait ModeArgs: PortableArgs {
    /// インターフェイス・幅・高さ・深さと、リフレッシュレート・旗。
    fn parts(self) -> (ComObject, (u32, u32, u32), (Number, Flags));
}

/// IDirectDraw2 からの引数。
impl ModeArgs for (ComObject, Number, Number, Number, Number, Flags) {
    fn parts(self) -> (ComObject, (u32, u32, u32), (Number, Flags)) {
        let (this, width, height, bpp, refresh, flags) = self;
        (this, (width.0, height.0, bpp.0), (refresh, flags))
    }
}

/// IDirectDraw の引数。リフレッシュレートと旗を受け取らない。
impl ModeArgs for (ComObject, Number, Number, Number) {
    fn parts(self) -> (ComObject, (u32, u32, u32), (Number, Flags)) {
        let (this, width, height, bpp) = self;
        (this, (width.0, height.0, bpp.0), (Number(0), Flags(0)))
    }
}

/// SetDisplayMode。
///
/// # 契約
/// - 後: 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。無いモード・並べない周波数・幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::guests ddmode::the_default_host_matches_windows) @test(sake::guests ddlegacy::the_default_host_matches_windows) @test(sake::guests ddhertz::the_default_host_matches_windows)
pub struct Mode<A>(PhantomData<A>);

impl<A: ModeArgs> Switching for Mode<A> {
    type Args = A;
    type Kept = (u32, Shown);

    fn check(state: Surfaces<'_>, args: A) -> Result<Check<Self::Kept>, Halt> {
        let (this, mode, rest) = args.parts();
        check_mode(&state, this, mode, rest)
    }

    fn switch(state: Surfaces<'_>, kept: Self::Kept, looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
        switch_mode(state, kept, looked, freed)
    }
}

/// RestoreDisplayMode: 表示モードを参照機の既定に戻して DD_OK。
pub struct Restore;

impl Switching for Restore {
    type Args = (ComObject,);
    type Kept = u32;

    fn check(state: Surfaces<'_>, (this,): Self::Args) -> Result<Check<u32>, Halt> {
        state.table.directdraw(this.0)?;
        Ok(Check::Look { window: None, size: None, kept: this.0 })
    }

    fn switch(mut state: Surfaces<'_>, this: u32, _: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
        unhold(&mut state, this, freed)?;
        let device = state.table.directdraw_mut(this)?;
        device.display.mode = None;
        let (before, window, exclusive) = (device.display.before.take(), device.level.map(|hwnd| hwnd.0), device.exclusive);
        let rest = before.into_iter().flat_map(|screen| moves(Change::Mode { exclusive, screen, bits: HOME_BITS })).collect();
        Ok(Covering::new(window.filter(|_| exclusive), rest, DD_OK, Initial::Clear))
    }
}

/// SetCooperativeLevel の行。
pub type SetCooperativeLevel = Switch<Cooperative>;
/// SetDisplayMode の行。
pub type SetDisplayMode = Switch<Mode<(ComObject, Number, Number, Number, Number, Flags)>>;
/// IDirectDraw::SetDisplayMode の行。
pub type SetDisplayModeFirst = Switch<Mode<(ComObject, Number, Number, Number)>>;
/// RestoreDisplayMode の行。
pub type RestoreDisplayMode = Switch<Restore>;
