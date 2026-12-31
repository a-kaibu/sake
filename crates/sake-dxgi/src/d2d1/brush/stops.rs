//! グラデーションの色の並びの物と、その生成と値を読む方法。色の扱いの判定は [`sake_d2d1_core::stops`]。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::stops::{Listed, Made, State, StopCollections};
use sake_save::Save;

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::object::{Object, Thing, owned};

/// 色の並びの一つの色 (D2D1_GRADIENT_STOP) の語の数。
const STOP_WORDS: usize = 5;

impl StopCollections for D2d1 {
    fn made(&self, at: u32) -> Option<Made> {
        if let Some(Object::Owned(_, Thing::Stops(stops))) = self.objects.kind_ref(at) { Some(stops.made) } else { None }
    }

    fn listed(&self, at: u32) -> Option<(&[[u32; 5]], u32)> {
        let Some(Object::Owned(_, Thing::Stops(stops))) = self.objects.kind_ref(at) else { return None };
        Some((&stops.stops, stops.extend))
    }
}

/// 色を読む方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Listed)]
pub(in crate::d2d1) fn listed_stops<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Listed<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Listed { collections: dll, guest: Guest::new(env, process) }
}

/// 値を読む方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> State)]
pub(in crate::d2d1) fn stop_collections<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> State<'a> {
    State { collections: ctx.dll_mut() }
}

/// 色の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::d2d1) struct Stops {
    /// 位置と、赤、緑、青、透け。
    pub(in crate::d2d1) stops: Vec<[u32; STOP_WORDS]>,
    /// 作り方。
    pub(in crate::d2d1) made: Made,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub(in crate::d2d1) extend: u32,
}


/// 色の並び `this`。
///
/// # 契約
/// - 拒む: 色の並びでなければ `NotObject`
/// - 後: その番地の物 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(in crate::d2d1) fn held_stops(dll: &D2d1, this: u32) -> Result<&Stops, D2d1Case> {
    match owned(dll, this)?.1 {
        Thing::Stops(stops) => Ok(stops),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => Err(D2d1Case::NotObject),
    }
}
