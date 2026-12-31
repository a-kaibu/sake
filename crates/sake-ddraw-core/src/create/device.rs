//! IDirect3D2・3・7 の CreateDevice と、装置の本体の作り方。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::surface::plane::{Format, Plane};
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Creating, NewFace, Plan};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CLASS_E_NOAGGREGATION, DD_OK, DDERR_INVALIDSURFACETYPE, DDERR_NO3D, DDERR_NOPALETTEATTACHED, E_INVALIDARG, E_NOINTERFACE};
use crate::creation::{DDSCAPS_3DDEVICE, DDSCAPS_VIDEOMEMORY};
use crate::devices::{DeviceFace, Edition, Entry, Named, Rasterizer, Refusal, rasterizer_of};
use crate::faces::{Direct3dVersion, Known};
use crate::held::{Device7, Early};
use crate::legacy::{LATER, LIGHT_STATES, first_state};
use crate::matrices::Matrices;
use crate::objects::{Kind, Table};
use crate::planes::Owner;
use crate::states::state_default;
use crate::surface::Surface;
use crate::texels::Texels;
use crate::tracking::{Counts, Executed};

#[cfg(test)]
mod tests;

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
fn identity_transforms() -> [[u32; 16]; 7] {
    let mut transforms = [[0u32; 16]; 7];
    for slot in &mut transforms {
        slot[0] = 0x3F80_0000;
        slot[5] = 0x3F80_0000;
        slot[10] = 0x3F80_0000;
        slot[15] = 0x3F80_0000;
    }
    transforms
}

/// 装置を作ったときのビューポート — 描画先いっぱいで z は 0 から 1 (d3d7vp.golden の vp)。
const fn initial_viewport(plane: &Plane) -> [u32; 6] {
    [0, 0, plane.width(), plane.height(), 0, 0x3F80_0000]
}

/// 描画先 `target` に描き、IDirect3D の版の `d3d` が作った、何も据えていない装置。
fn made(rasterizer: Rasterizer, owner: Owner, (d3d, target): (u32, u32), viewport: [u32; 6]) -> Device7 {
    Device7 { rasterizer, owner, d3d, surface: target, vertex_buffer: None, states: [0; 256], in_scene: false, viewport, transforms: identity_transforms(), textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0x01ff_f000, [0x4500_0000, 0, 0x4500_0000, 0]), clip_planes: Vec::new(), early: None }
}

/// 試験の装置。
#[cfg(test)]
pub(crate) fn made_on(target: u32) -> Device7 {
    made(Rasterizer::Rgb, Owner::borrowed(0), (0, target), [0; 6])
}

/// 描画先 `target` と描く仕組みで装置を作れない理由。
///
/// # 契約
/// - 後: DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D、色表の無い 8 ビットの面は DDERR_NOPALETTEATTACHED、作れれば `None` @test(ddraw_targets_need_the_3d_caps) @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
const fn unusable_target(target: &Surface, rasterizer: Rasterizer) -> Option<u32> {
    let in_video = target.is(DDSCAPS_VIDEOMEMORY);
    match (target.is(DDSCAPS_3DDEVICE), rasterizer, in_video) {
        (false, _, _) => Some(DDERR_INVALIDSURFACETYPE),
        (true, Rasterizer::Hal | Rasterizer::Tnl, false) => Some(DDERR_NO3D),
        (true, Rasterizer::Hal | Rasterizer::Tnl, true) | (true, Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Ramp, _) => {
            // 色表の要る面に色表が無い (kikizake の D3D7.DEVICE)
            if matches!(target.plane.format(), Format::Indexed8) && target.palette.is_none() { Some(DDERR_NOPALETTEATTACHED) } else { None }
        }
    }
}

impl Table {
    /// Direct3D 6 までの装置 `this` の、版だけの状態。
    pub(crate) fn early(&self, this: u32) -> Result<&Early, Halt> {
        self.any_device7(this)?.early.as_ref().ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))
    }
}

/// 出力先へ NULL を書いて `value` を返す。
fn cleared<P>(state: &mut Surfaces<'_>, out: Va, value: u32) -> Result<Plan<P>, Halt> {
    state.put_words(out, &[0])?;
    Ok(Plan::Done(value))
}

/// ゲストの装置の GUID が指すもの。
fn named(state: &mut Surfaces<'_>, guid: Va) -> Result<Named, Halt> {
    Ok(Named::of(&state.read(guid, 16)?))
}

/// IDirect3D7::CreateDevice。
///
/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない GUID、描画先が DirectDraw の面でない、
///   書けない出力先なら扱わない使い方。IDirectDraw・2 から求めた IDirect3D7 と知らない GUID は E_INVALIDARG、参照の装置と NULL の装置は E_NOINTERFACE、
///   DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D で、
///   知らない GUID の他は出力先に NULL を書く @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 後: 面を描画先に持ちレンダーステートを既定にした装置を参照の数 1 で作り、渡された版の面の参照を一つと、IDirect3D7 の持ち主の参照を
///   [`Rasterizer::holds`] だけ増やし、その番地を書いて DD_OK
pub struct CreateDevice7;

/// 区画を待つ装置。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opening7 {
    rasterizer: Rasterizer,
    d3d: u32,
    maker: u32,
    target: u32,
    out: Va,
}

impl Creating for CreateDevice7 {
    type Args = (ComObject, Va, Va, Va);
    type Pending = Opening7;

    fn plan(mut state: Surfaces<'_>, (this, guid, target, out): Self::Args) -> Result<Plan<Opening7>, Halt> {
        let &Kind::Direct3d { owner: maker, version: Direct3dVersion::Seventh } = state.table.kind(this.0)? else { return Err(Halt::Refused(DdrawCase::NotDirect3d7.into())) };
        if !state.table.draw_version(maker)?.held() {
            return cleared(&mut state, out, E_INVALIDARG);
        }
        let rasterizer = match rasterizer_of(named(&mut state, guid)?, Entry::Seventh) {
            Ok(rasterizer) => rasterizer,
            Err(Refusal::Invalid) => return Ok(Plan::Done(E_INVALIDARG)),
            Err(Refusal::NoInterface) => return cleared(&mut state, out, E_NOINTERFACE),
        };
        if let Some(error) = unusable_target(state.table.surface(target.get())?, rasterizer) {
            return cleared(&mut state, out, error);
        }
        Ok(Plan::Make(NewFace::Device7, Opening7 { rasterizer, d3d: this.0, maker, target: target.get(), out }))
    }

    fn finish(mut state: Surfaces<'_>, Opening7 { rasterizer, d3d, maker, target, out }: Opening7, at: u32) -> Result<u32, Halt> {
        let drawn = state.table.surface(target)?;
        let has_depth = drawn.zbuf().is_some();
        let viewport = initial_viewport(&drawn.plane);
        state.table.retain(ComObject(target), 1)?;
        state.table.retain(ComObject(maker), rasterizer.holds())?;
        let mut device = made(rasterizer, Owner { face: maker, refs: rasterizer.holds() }, (d3d, target), viewport);
        device.states = core::array::from_fn(|index| state_default(rasterizer, index).absent(Absent::Unset, 0));
        // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる (d3d7zbuf.golden の rs7)
        if has_depth && let Some(slot) = device.states.get_mut(7) {
            *slot = 1;
        }
        state.table.insert(at, Kind::Device7(Box::new(device)));
        state.put_words(out, &[at])?;
        Ok(DD_OK)
    }
}

/// Direct3D 6 までの装置を、描画先の面 `target` に作る前の注文。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opening {
    rasterizer: Rasterizer,
    root: u32,
    target: u32,
    edition: Edition,
}

/// GUID `wanted` の装置を `target` に作れるかを調べる。作れなければ返す値。
///
/// 実機の確かめる順は、知らない GUID、描画先の性質、描画先の色表、描画先の置き場、参照の装置と NULL の装置 (guest/d3d6make.golden)。
pub(crate) fn opening(state: &Surfaces<'_>, (root, target): (u32, u32), wanted: Named, edition: Edition) -> Result<Result<Opening, u32>, Halt> {
    let chosen = rasterizer_of(wanted, edition.entry());
    if chosen == Err(Refusal::Invalid) {
        return Ok(Err(E_INVALIDARG));
    }
    // 参照の装置と NULL の装置も、ソフトウェアの装置と同じに描画先を確かめてから断る。
    let drawn = state.table.surface(target)?;
    let tried = match chosen {
        Ok(rasterizer) => rasterizer,
        Err(Refusal::NoInterface | Refusal::Invalid) => Rasterizer::Rgb,
    };
    // Direct3D 7 と違い、色表の無いことを描画先の置き場より先に確かめる (guest/d3d6make.golden の hal)。
    if drawn.is(DDSCAPS_3DDEVICE) && matches!(drawn.plane.format(), Format::Indexed8) && drawn.palette.is_none() {
        return Ok(Err(DDERR_NOPALETTEATTACHED));
    }
    if let Some(error) = unusable_target(drawn, tried) {
        return Ok(Err(error));
    }
    Ok(match chosen {
        Ok(rasterizer) => Ok(Opening { rasterizer, root, target, edition }),
        Err(Refusal::NoInterface) => Err(E_NOINTERFACE),
        Err(Refusal::Invalid) => Err(E_INVALIDARG),
    })
}

impl Opening {
    pub(crate) const fn edition(&self) -> Edition {
        self.edition
    }

    pub(crate) const fn target(&self) -> u32 {
        self.target
    }
}

/// 版 `edition` の装置が区画を頼むインターフェイス。
pub(crate) const fn device_face(edition: Edition) -> NewFace {
    NewFace::Device(match edition.face() {
        DeviceFace::Unknown | DeviceFace::First => DeviceFace::First,
        DeviceFace::Second => DeviceFace::Second,
        DeviceFace::Third => DeviceFace::Third,
    })
}

/// 区画 `at` に、注文の装置を入れる。
pub(crate) fn open(state: &mut Surfaces<'_>, Opening { rasterizer, root, target, edition }: Opening, at: u32) -> Result<(), Halt> {
    let drawn = state.table.surface(target)?;
    let mut device = made(rasterizer, Owner::borrowed(drawn.owner.face), (root, target), initial_viewport(&drawn.plane));
    for (index, slot) in device.states.iter_mut().enumerate() {
        // 136 から後ろは Direct3D 7 の状態で、ゲストの置いた値は別に覚える。
        *slot = if index < LATER { first_state(edition, index).absent(Absent::Unset, 0) } else { 0 };
    }
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる。
    if drawn.zbuf().is_some()
        && let Some(slot) = device.states.get_mut(7)
    {
        *slot = 1;
    }
    device.early = Some(Early { edition, faces: Known::new(), light_states: LIGHT_STATES, later: [u32::MAX; 120], viewports: Vec::new(), current: None, seconds: Vec::new(), batch: None, texels: Texels::default(), counts: Counts::default(), tracked: (true, true), matrices: Matrices::default(), executed: Executed::default(), picked: Vec::new(), bound: [0; 3] });
    state.table.insert(at, Kind::Device7(Box::new(device)));
    Ok(())
}

/// 区画を待つ、IDirect3D2・3 の装置。
#[derive(Clone, Copy, Debug, Save)]
pub struct Ordered {
    opening: Opening,
    out: Va,
}

/// IDirect3D2・3 の CreateDevice の区画を頼む前。
fn order(mut state: Surfaces<'_>, (this, guid, target, out): (ComObject, Va, ComObject, Va), edition: Edition) -> Result<Plan<Ordered>, Halt> {
    let wanted = named(&mut state, guid)?;
    match opening(&state, (this.0, target.0), wanted, edition)? {
        Ok(opening) => Ok(Plan::Make(device_face(edition), Ordered { opening, out })),
        Err(error) => cleared(&mut state, out, error),
    }
}

/// 装置を入れ、描画先の参照を増やして番地を書く。
fn deliver(mut state: Surfaces<'_>, Ordered { opening, out }: Ordered, at: u32) -> Result<u32, Halt> {
    open(&mut state, opening, at)?;
    state.table.retain(ComObject(opening.target), 1)?;
    state.put_words(out, &[at])?;
    Ok(DD_OK)
}

/// IDirect3D2::CreateDevice。
pub struct CreateDevice2;

impl Creating for CreateDevice2 {
    type Args = (ComObject, Va, ComObject, Va);
    type Pending = Ordered;

    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Ordered>, Halt> {
        order(state, args, Edition::Second)
    }

    fn finish(state: Surfaces<'_>, ordered: Ordered, at: u32) -> Result<u32, Halt> {
        deliver(state, ordered, at)
    }
}

/// IDirect3D3::CreateDevice。集約は受けず、出力先には触れない。
pub struct CreateDevice3;

impl Creating for CreateDevice3 {
    type Args = (ComObject, Va, ComObject, Va, ComObject);
    type Pending = Ordered;

    fn plan(state: Surfaces<'_>, (this, guid, target, out, outer): Self::Args) -> Result<Plan<Ordered>, Halt> {
        if outer.0 != 0 {
            return Ok(Plan::Done(CLASS_E_NOAGGREGATION));
        }
        order(state, (this, guid, target, out), Edition::Third)
    }

    fn finish(state: Surfaces<'_>, ordered: Ordered, at: u32) -> Result<u32, Halt> {
        deliver(state, ordered, at)
    }
}
