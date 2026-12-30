//! 工場 (ID2D1Factory) の作り方と方法、全ての物に共通の GetFactory。
//!
//! 作る方法は、誤りのとき出力先に NULL を書く (guest/d2dfact.golden の *=0x8… out= の行)。

use sake_d2d1_core::factory::{CreateFactory, Factories, NewFactory};
use sake_save::Save;
use super::D2d1;
use super::object::{Object, answering, create, given, stranger};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use sake_d2d1_core::Refused;
pub(super) use sake_vector::form::DPI;


/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;


/// 工場を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateFactory", step(factories) CreateFactory, loads Unmeasured),
];

/// 語の並びを数と見る。
///
/// # 契約
/// - 後: どのビットも変えない @kani(d2d_values_are_kept)
pub(super) fn reals<const N: usize>(words: [u32; N]) -> [Real; N] {
    words.map(Real::from_bits)
}

/// 作れなかった答え: 出力先 `out` に NULL を書き、`failure` を返す。
///
/// # 契約
/// - 拒む: NULL の出力先は `NullPointer`
/// - 後: 書ければ `failure`、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, u32) -> Result<Reply, End>)]
pub(super) fn refuse(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, failure: u32) -> Result<Reply, End> {
    given(api, &[out])?;
    Ok(Reply::after(ctx.write_or_raise(out, &0_u32.to_le_bytes())?, Reply::Return(failure)))
}

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;

/// core の判定が作れないと言った理由 `why` で答える。
///
/// # 契約
/// - 拒む: 測っていない組か、`out` が NULL なら `End`
/// - 後: `out` に NULL を書き、理由の HRESULT @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 失敗: 変えない ctx
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Refused) -> Result<Reply, End>)]
pub(super) fn refused(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, why: Refused) -> Result<Reply, End> {
    let failure = match why {
        Refused::Argument => E_INVALIDARG,
        Refused::PixelFormat => UNSUPPORTED_FORMAT,
        Refused::Memory => E_OUTOFMEMORY,
        Refused::Unmeasured(what) => return Err(unsupported(api, D2d1Case::from(what))),
    };
    refuse(ctx, api, out, failure)
}

/// D2D1CreateFactory の借りる状態。
fn factories<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Factories<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Factories { refused: &mut dll.refused, guest: Guest::new(env, process) }
}

impl Carry<D2d1> for NewFactory {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "D2D1CreateFactory";
        let main = create(ctx, API, Object::Factory)?;
        let address = answering(ctx, API, main, self.iid)?.ok_or(state("工場が答えない IID で作った"))?;
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("工場を作る頼みは後から届かない"))
    }
}

/// 方法 `api` を呼んだ `this` が工場であることを確かめる。
pub(super) fn factory(dll: &D2d1, api: &'static str, this: u32) -> Result<(), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Factory) => Ok(()),
        Some(Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}
