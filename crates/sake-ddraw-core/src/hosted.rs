//! 外の助けを一つ二つ借りる関数: クリッパのウィンドウ、ビューポートの背景の深度面、DC からの面。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Hdc, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CO_E_NOTINITIALIZED, DD_OK, DDERR_NOTFOUND, E_INVALIDARG};
use crate::create::NewFace;
use crate::create::face::Face;
use crate::device7::broken;
use crate::faces::SurfaceVersion;
use crate::release::Free;
use crate::scene::Backdrop;

/// 外に頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// このウィンドウがあるか。
    IsWindow(u32),
    /// 画面の DC を一つ。
    ScreenDc,
    /// インターフェイスの区画を一つ。
    Object(NewFace),
    /// 表から外したものを返す。
    Free(Vec<Free>),
}

/// [`Host`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// ウィンドウがあるか。
    Window(bool),
    /// 画面の DC。
    Dc(u32),
    /// 区画の番地。
    Object(u32),
    /// 返した。
    Freed,
}

impl Ask for Host {
    type Reply = Heard;
}

/// DD_OK で終える。
const fn done<N>() -> Result<Step<Host, N>, Halt> {
    Ok(Step::Done(Answer::new(DD_OK)))
}

/// `value` で終える。
const fn answer<N>(value: u32) -> Result<Step<Host, N>, Halt> {
    Ok(Step::Done(Answer::new(value)))
}

/// IDirectDrawClipper::SetHWnd。クリッパのウィンドウをそれにして DD_OK。実機: NULL を渡すと、ウィンドウを外して DD_OK (ddcom.golden)。
pub struct SetHwnd;

/// ウィンドウがあると分かるのを待つクリッパ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Aiming {
    this: u32,
    hwnd: u32,
}

/// クリッパ `this` のウィンドウを `hwnd` (0 なら無し) にする。
fn aim(state: &mut Surfaces<'_>, Aiming { this, hwnd }: Aiming) -> Result<Step<Host, Aiming>, Halt> {
    state.table.clipper_mut(this)?.hwnd = (hwnd != 0).then_some(Hwnd(hwnd));
    done()
}

/// 測っていない旗か、ウィンドウでないもの。
fn not_window() -> Halt {
    Halt::Refused(DdrawCase::OtherFlagsOrNotWindow.into())
}

impl Operation for SetHwnd {
    type Args = (ComObject, Flags, Hwnd);
    type State<'a> = Surfaces<'a>;
    type Ask = Host;
    type Next = Aiming;

    fn start(mut state: Surfaces<'_>, (this, flags, hwnd): Self::Args) -> Result<Step<Host, Aiming>, Halt> {
        if state.table.uninitialized(this.0) {
            return answer(CO_E_NOTINITIALIZED);
        }
        if flags.0 != 0 {
            return Err(not_window());
        }
        let aiming = Aiming { this: this.0, hwnd: hwnd.0 };
        if hwnd.0 == 0 { aim(&mut state, aiming) } else { Ok(Step::Ask(Host::IsWindow(hwnd.0), aiming)) }
    }

    fn resume(mut state: Surfaces<'_>, aiming: Aiming, heard: Heard) -> Result<Step<Host, Aiming>, Halt> {
        match heard {
            Heard::Window(true) => aim(&mut state, aiming),
            Heard::Window(false) => Err(not_window()),
            Heard::Dc(_) | Heard::Object(_) | Heard::Freed => Err(broken("頼んでいない答え")),
        }
    }
}

/// 背景の深度面を付ける続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Depthing {
    /// 面の版ごとのインターフェイスの区画を待つ。
    Making {
        /// ビューポート。
        this: u32,
        /// 面の本体。
        core: u32,
    },
    /// 前の深度面の後始末を待つ。
    Freeing,
}

/// ビューポート `this` の背景の深度面を `face` にして、前に覚えたインターフェイスの参照を一つ手放す。
fn replace(state: &mut Surfaces<'_>, this: u32, face: Option<u32>) -> Result<Step<Host, Depthing>, Halt> {
    let viewport = state.table.viewport_mut(this)?;
    let before = viewport.depth;
    viewport.depth = face.map(|face| Backdrop { face });
    let mut freed = Vec::new();
    if let Some(Backdrop { face }) = before
        && state.table.objects.contains_key(&face)
    {
        state.table.release(ComObject(face), 1, &mut freed)?;
    }
    if freed.is_empty() { done() } else { Ok(Step::Ask(Host::Free(freed), Depthing::Freeing)) }
}

/// IDirect3DViewport2・3::SetBackgroundDepth。
pub struct SetBackgroundDepth;

impl Operation for SetBackgroundDepth {
    type Args = (ComObject, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Host;
    type Next = Depthing;

    fn start(mut state: Surfaces<'_>, (this, given): Self::Args) -> Result<Step<Host, Depthing>, Halt> {
        if given.0 != 0 {
            state.table.surface(state.table.core_of(given.0))?;
        }
        replace(&mut state, this.0, (given.0 != 0).then_some(given.0))
    }

    fn resume(_: Surfaces<'_>, _: Depthing, _: Heard) -> Result<Step<Host, Depthing>, Halt> {
        done()
    }
}

/// 面 `core` の IDirectDrawSurface の番地 `face` に参照を一つ足して、背景の深度面にする。
fn deepen(state: &mut Surfaces<'_>, this: u32, face: u32) -> Result<Step<Host, Depthing>, Halt> {
    state.table.retain(ComObject(face), 1)?;
    replace(state, this, Some(face))
}

/// IDirect3DViewport3::SetBackgroundDepth2。
pub struct SetBackgroundDepth2;

impl Operation for SetBackgroundDepth2 {
    type Args = (ComObject, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Host;
    type Next = Depthing;

    fn start(mut state: Surfaces<'_>, (this, given): Self::Args) -> Result<Step<Host, Depthing>, Halt> {
        if given.0 == 0 {
            return replace(&mut state, this.0, None);
        }
        let core = state.table.core_of(given.0);
        let face = Face::Surface { core, version: SurfaceVersion::First };
        match state.table.known_face(face)? {
            Some(at) => deepen(&mut state, this.0, at),
            None => Ok(Step::Ask(Host::Object(NewFace::Of(face)), Depthing::Making { this: this.0, core })),
        }
    }

    fn resume(mut state: Surfaces<'_>, next: Depthing, heard: Heard) -> Result<Step<Host, Depthing>, Halt> {
        match (next, heard) {
            (Depthing::Making { this, core }, Heard::Object(at)) => {
                state.table.add_face(Face::Surface { core, version: SurfaceVersion::First }, at)?;
                deepen(&mut state, this, at)
            }
            (Depthing::Freeing, Heard::Freed) => done(),
            (Depthing::Making { .. } | Depthing::Freeing, _) => Err(broken("頼んでいない答え")),
        }
    }
}

/// ddraw.dll の関数 GetSurfaceFromDC: DC の面と、面の DirectDraw の表示の装置の DC。
///
/// `out` が NULL なら E_INVALIDARG、`device_dc` が NULL なら面へ NULL を書いて E_INVALIDARG、GetDC の DC でなければ両方へ NULL を書いて DDERR_NOTFOUND。
/// ほかは IDirectDrawSurface に参照を一つ足して書き、画面の DC を書いて DD_OK。
pub struct SurfaceFromDc;

/// 画面の DC か面の区画を待つ間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Finding {
    out: Va,
    device_dc: Va,
    core: u32,
    screen: u32,
}

/// 画面の DC を DirectDraw に覚えてから、面を渡す。
fn hand(state: &mut Surfaces<'_>, finding: Finding) -> Result<Step<Host, Finding>, Halt> {
    let maker = state.table.surface(finding.core)?.owner.face;
    state.table.directdraw_mut(maker)?.screen_dc = Some(finding.screen);
    let face = Face::Surface { core: finding.core, version: SurfaceVersion::First };
    match state.table.known_face(face)? {
        Some(at) => write(state, finding, at),
        None => Ok(Step::Ask(Host::Object(NewFace::Of(face)), finding)),
    }
}

/// 面の番地 `face` に参照を足して書き、画面の DC を書く。
fn write(state: &mut Surfaces<'_>, finding: Finding, face: u32) -> Result<Step<Host, Finding>, Halt> {
    state.lend(finding.out, ComObject(face))?;
    state.put_words(finding.device_dc, &[finding.screen])?;
    done()
}

impl Operation for SurfaceFromDc {
    type Args = (Hdc, Va, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = Host;
    type Next = Finding;

    fn start(mut state: Surfaces<'_>, (hdc, out, device_dc): Self::Args) -> Result<Step<Host, Finding>, Halt> {
        if out.get() == 0 {
            return answer(E_INVALIDARG);
        }
        if device_dc.get() == 0 {
            state.put_words(out, &[0])?;
            return answer(E_INVALIDARG);
        }
        let Some(core) = state.table.surface_of_dc(hdc.0) else {
            state.put_words(out, &[0])?;
            state.put_words(device_dc, &[0])?;
            return answer(DDERR_NOTFOUND);
        };
        let maker = state.table.surface(core)?.owner.face;
        let known = state.table.directdraw(maker)?.screen_dc;
        let finding = Finding { out, device_dc, core, screen: 0 };
        match known {
            Some(screen) => hand(&mut state, Finding { screen, ..finding }),
            None => Ok(Step::Ask(Host::ScreenDc, finding)),
        }
    }

    fn resume(mut state: Surfaces<'_>, finding: Finding, heard: Heard) -> Result<Step<Host, Finding>, Halt> {
        match heard {
            Heard::Dc(screen) => hand(&mut state, Finding { screen, ..finding }),
            Heard::Object(at) => {
                state.table.add_face(Face::Surface { core: finding.core, version: SurfaceVersion::First }, at)?;
                write(&mut state, finding, at)
            }
            Heard::Window(_) | Heard::Freed => Err(broken("頼んでいない答え")),
        }
    }
}
