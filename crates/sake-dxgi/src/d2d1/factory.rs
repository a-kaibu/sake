//! 工場 (ID2D1Factory) の作り方と方法、全ての物に共通の GetFactory。
//!
//! 作る方法は、誤りのとき出力先に NULL を書く (guest/d2dfact.golden の *=0x8… out= の行)。

use sake_d2d1_core::factory::{CreateFactory, Factories, NewFactory};
use sake_save::Save;
use super::D2d1;
use super::object::{Object, answering, create};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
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

