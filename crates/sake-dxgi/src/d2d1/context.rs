//! 装置の文脈 (ID2D1DeviceContext) の作り方と、描画先に無い方法。
//!
//! 描く方法と状態の方法は、ウィンドウや合わせた描画先と同じ関数 ([`super::draw`]、[`super::state`]) が答える。描く先の無い文脈は、大きさも形式も 0 で、
//! 描く方法が誤りを覚える (guest/d2dcontext.golden と d2dunset.golden)。

use sake_save::Save;
use super::D2d1;
use super::cases::D2d1Case;
use super::device::device;
use super::factory::{DPI, answer};
use super::form::Format;
use super::object::{Object, Thing, create, given, hand_over, thing};
use super::target::{Place, Target, change, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Flags};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

/// 最後の混ぜ方 (D2D1_PRIMITIVE_BLEND_MAX)。
const LAST_BLEND: u32 = 4;
/// 最後の長さの単位 (D2D1_UNIT_MODE_PIXELS)。
const LAST_UNIT: u32 = 1;
/// 測った選択肢 (D2D1_DEVICE_CONTEXT_OPTIONS) の全ての印。
const KNOWN_OPTIONS: u32 = 3;
/// 初めの描き方 (D2D1_RENDERING_CONTROLS): 決めていない精度と、1024 x 1024 画素の升。
const CONTROLS: [u32; 3] = [0, 1024, 1024];

/// 描く方法の混ぜ方と、長さの単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Modes {
    /// 混ぜ方 (D2D1_PRIMITIVE_BLEND)。
    #[save(1)]
    blend: u32,
    /// 長さの単位 (D2D1_UNIT_MODE)。
    #[save(2)]
    unit: u32,
}

impl Modes {
    /// 作った直後の、上に重ねる混ぜ方と、1/96 インチの単位。
    pub(super) const PLAIN: Modes = Modes { blend: 0, unit: 0 };

    /// 混ぜ方を `blend` に変えた後の状態。
    ///
    /// # 契約
    /// - 後: 0 から 4 なら `blend`、他は元のまま。長さの単位は変わらない @kani(d2d_context_modes) @test(sake::guests d2dcontext::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    pub(super) const fn blending(self, blend: u32) -> Modes {
        if blend > LAST_BLEND { self } else { Modes { blend, ..self } }
    }

    /// 長さの単位を `unit` に変えた後の状態。
    ///
    /// # 契約
    /// - 後: 0 か 1 なら `unit`、他は元のまま。混ぜ方は変わらない @kani(d2d_context_modes) @test(sake::guests d2dcontext::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    pub(super) const fn measuring(self, unit: u32) -> Modes {
        if unit > LAST_UNIT { self } else { Modes { unit, ..self } }
    }

    /// 混ぜ方と長さの単位の番号。
    pub(super) const fn numbers(self) -> [u32; 2] {
        [self.blend, self.unit]
    }
}

/// ID2D1Device::CreateDeviceContext。
///
/// # 契約
/// - 拒む: 装置のポインタでないか、NULL の出力先か、測っていない選択肢なら `End`
/// - 後: 装置の、描く先の無い文脈を作って S_OK。一インチの点の数は 96 @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn create_device_context(ctx: &mut Ctx<'_, '_, D2d1>, (this, options, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Device::CreateDeviceContext";
    let factory = device(ctx.dll_mut(), API, this.0)?.factory;
    given(API, &[out])?;
    if options.0 & !KNOWN_OPTIONS != 0 {
        return Err(unsupported(API, D2d1Case::UnmeasuredOptions));
    }
    let made = Target::new(factory, Place::Context, ([0, 0], Format { code: 0, alpha: 0 }), [DPI; 2]);
    let made = create(ctx, API, Object::Owned(this.0, Thing::Target(Box::new(made))))?;
    Ok(ctx.write_or_raise(out, &made.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

/// ID2D1DeviceContext::GetDevice。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 属する装置の参照を一つ増やしてポインタを書く @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::GetDevice";
    given(API, &[out])?;
    target(ctx.dll(), API, this.0)?;
    let owner = thing(ctx.dll(), API, this.0)?.0;
    hand_over(ctx, API, owner, out, Reply::Return(0))
}

/// ID2D1DeviceContext::GetTarget。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 描く先のビットマップの参照を一つ増やしてポインタを書く。描く先の無い文脈は NULL を書く @test(sake::guests d2dunset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::GetTarget";
    given(API, &[out])?;
    match target(ctx.dll(), API, this.0)?.place.bitmap() {
        Some(bitmap) => hand_over(ctx, API, bitmap, out, Reply::Return(0)),
        None => answer(ctx, API, out, &[0]),
    }
}

/// ID2D1DeviceContext::GetRenderingControls。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 決めていない精度と、1024 x 1024 画素の升を書く @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_rendering_controls(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::GetRenderingControls";
    target(ctx.dll(), API, this.0)?;
    answer(ctx, API, out, &CONTROLS)
}

/// ID2D1DeviceContext::SetPrimitiveBlend。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 混ぜ方は [`Modes::blending`] @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_primitive_blend(ctx: &mut Ctx<'_, '_, D2d1>, (this, blend): (ComObject, EnumNumber)) -> Result<Reply, End> {
    let target = change(ctx, "ID2D1DeviceContext::SetPrimitiveBlend", this.0)?;
    target.modes = target.modes.blending(blend.0);
    Ok(Reply::Return(0))
}

/// ID2D1DeviceContext::GetPrimitiveBlend。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 混ぜ方 @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_primitive_blend(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [blend, _] = target(ctx.dll(), "ID2D1DeviceContext::GetPrimitiveBlend", this.0)?.modes.numbers();
    Ok(Reply::Return(blend))
}

/// ID2D1DeviceContext::SetUnitMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 長さの単位は [`Modes::measuring`] @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_unit_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, unit): (ComObject, EnumNumber)) -> Result<Reply, End> {
    let target = change(ctx, "ID2D1DeviceContext::SetUnitMode", this.0)?;
    target.modes = target.modes.measuring(unit.0);
    Ok(Reply::Return(0))
}

/// ID2D1DeviceContext::GetUnitMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 長さの単位 @test(sake::guests d2dcontext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_unit_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [_, unit] = target(ctx.dll(), "ID2D1DeviceContext::GetUnitMode", this.0)?.modes.numbers();
    Ok(Reply::Return(unit))
}
