//! Direct2D のオブジェクトの種類と状態、参照の数、IUnknown の方法。
//!
//! 工場の作った物は工場の参照を一つ、図形の集まりと変換した図形は元の図形の参照を (同じ図形でも並びの数だけ)、口は道の参照を一つ持ち、
//! 消えるときに返す (guest/d2dfact.golden の *.refs と *.release)。描画先の作った物は、作った描画先でなく、描画先の装置を持つ。

use sake_d2d1_core::effects::Effect;
use sake_d2d1_core::lists::List;
use sake_save::Save;
use sake_d2d1_core::state::Block;

use super::layout;
use super::bitmap::Bitmap;
use super::brush::{Linear, Solid, Stops};
use super::brush::radial::RadialBrush;
use sake_d2d1_core::bbrush::BitmapBrush;
use super::device::Device;
use super::figure::Outline;
use sake_d2d1_core::interfaces::Class;
use super::path::Path;
use super::stroke::Stroke;
use super::surface::{SURFACE_REFS, Shared};
use super::target::{Place, Target, returns};
use sake_d3d11_core::lives::Id;
use sake_vector::real::Real;

mod unknown;
mod lookup;
pub(super) use unknown::{answering, release, droppings, querying};
pub(super) use lookup::{stranger, owned, thing, create};

/// 図形の集まり。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Group {
    /// 塗り方 (D2D1_FILL_MODE)。
    pub(super) mode: u32,
    /// 元の図形のポインタ。
    pub(super) sources: Vec<u32>,
}

/// 工場の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Body {
    /// 長方形 (左、上、右、下)。
    Rectangle([Real; 4]),
    /// 角の丸い長方形 (長方形と、横と縦の半径)。
    Rounded([Real; 6]),
    /// 楕円 (中心と、横と縦の半径)。
    Ellipse([Real; 4]),
    /// 図形の集まり。
    Group(Group),
    /// 変換した図形: 元の図形のポインタと行列。
    Transformed(u32, [Real; 6]),
    /// 道と、口が受けた輪郭。
    Path(Path, Outline),
    /// 線の書式。
    Stroke(Stroke),
    /// 描画の状態 (D2D1_DRAWING_STATE_DESCRIPTION の 12 語) と、持つ描画の設定 (無ければ 0)。設定の参照を一つ持つ。
    Block(Block, u32),
}

/// オブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Object {
    /// 工場。
    Factory,
    /// 工場 (ポインタ) の作った物。
    Made(u32, Body),
    /// 道 (ポインタ) の口。
    Sink(u32),
    /// 装置。描画先の作る物が同じ装置の物かを決める。
    Device(Device),
    /// 装置 (ポインタ) に属する物。
    Owned(u32, Thing),
    /// レイアウトを描く間だけ生きる描き手。描画先とブラシのポインタと、画素に揃えないか。
    Renderer(layout::Painter),
}

/// 描画先と、描画先の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Thing {
    /// 描画先。
    Target(Box<Target>),
    /// ビットマップ。
    Bitmap(Bitmap),
    /// 単色のブラシ。
    Solid(Solid),
    /// 線形グラデーションのブラシ。
    Linear(Linear),
    /// 色の並び。
    Stops(Stops),
    /// DXGI の面のビットマップ。
    Shared(Shared),
    /// 円形グラデーションのブラシ。
    Radial(RadialBrush),
    /// ビットマップのブラシ。
    BitmapBrush(BitmapBrush),
    /// レイヤー。大きさ (作るときに渡した幅と高さ)。
    Layer([Real; 2]),
    /// 描画命令の記録。
    List(List),
    /// エフェクト。
    Effect(Effect),
}

impl Thing {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: 物の種類。描画先は描く先で決まる @test(sake::guests d2dtarget::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Thing::Target(target) => match target.place {
                Place::Window { .. } => Class::WindowTarget,
                Place::Bitmap(_) => Class::BitmapTarget,
                Place::Dc { .. } => Class::DcTarget,
                Place::Wic { .. } => Class::WicTarget,
                Place::Context | Place::Bound(_) | Place::Recording(_) => Class::Context,
            },
            Thing::Bitmap(_) | Thing::Shared(_) => Class::Bitmap,
            Thing::Solid(_) => Class::Solid,
            Thing::Linear(_) => Class::Linear,
            Thing::Radial(_) => Class::Radial,
            Thing::BitmapBrush(brush) if brush.source.is_some() => Class::ImageBrush,
            Thing::BitmapBrush(_) => Class::BitmapBrush,
            Thing::Stops(_) => Class::Stops,
            Thing::Layer(_) => Class::Layer,
            Thing::List(_) => Class::CommandList,
            Thing::Effect(_) => Class::Effect,
        }
    }

    /// 属する装置の参照を幾つ持つか。
    ///
    /// # 契約
    /// - 後: 描画先は [`Place::DEVICE_REFS`]、他は 1 @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    const fn device_refs(&self) -> usize {
        match self {
            Thing::Target(_) => Place::DEVICE_REFS,
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => 1,
        }
    }

    /// 装置の他に、参照を一つずつ持つオブジェクトのポインタ。
    ///
    /// # 契約
    /// - 後: 描画先は工場を二つと、描く先のビットマップを二つ (文脈の描く先は一つ)。グラデーションのブラシは色の並び、ビットマップのブラシはビットマップ @kani(d2d_device_objects_hold_their_parts) @kani(d2d_linear_brushes_hold_their_stops) @kani(d2d_radial_brushes_hold_their_stops) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn holds(&self) -> Vec<u32> {
        match self {
            Thing::Target(target) => match (&target.place, target.place.bitmap()) {
                (Place::Bound(bitmap), _) => vec![target.factory, target.factory, *bitmap],
                (_, Some(bitmap)) => vec![target.factory, target.factory, bitmap, bitmap],
                (_, None) => vec![target.factory; 2],
            },
            Thing::Linear(linear) => vec![linear.stops],
            Thing::Radial(radial) => vec![radial.stops],
            Thing::BitmapBrush(brush) if brush.bitmap != 0 => vec![brush.bitmap],
            Thing::Effect(effect) if effect.inputs() != (0, 0) => bound(effect.inputs()),
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => Vec::new(),
        }
    }
}

/// エフェクトが参照を持つ入力。0 は入力の無い所。
///
/// # 契約
/// - 後: 0 でない入力だけを順に返す @kani(d2d_device_objects_hold_their_parts)
fn bound((first, second): (u32, u32)) -> Vec<u32> {
    match (first == 0, second == 0) {
        (false, false) => vec![first, second],
        (false, true) => vec![first],
        (true, false) => vec![second],
        (true, true) => Vec::new(),
    }
}

impl Body {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: 物の種類 @test(sake::guests d2dfact::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Body::Rectangle(_) => Class::Rectangle,
            Body::Rounded(_) => Class::Rounded,
            Body::Ellipse(_) => Class::Ellipse,
            Body::Group(_) => Class::Group,
            Body::Transformed(..) => Class::Transformed,
            Body::Path(..) => Class::Path,
            Body::Stroke(_) => Class::Stroke,
            Body::Block(..) => Class::Block,
        }
    }

    /// 図形 (ID2D1Geometry) か。
    ///
    /// # 契約
    /// - 後: 線の書式と描画の状態の他は `true` @kani(d2d_geometries_are_told_apart)
    pub(super) const fn is_geometry(&self) -> bool {
        match self {
            Body::Rectangle(_) | Body::Rounded(_) | Body::Ellipse(_) | Body::Group(_) | Body::Transformed(..) | Body::Path(..) => true,
            Body::Stroke(_) | Body::Block(..) => false,
        }
    }
}

impl Object {
    /// 照会に答える種類。
    ///
    /// # 契約
    /// - 後: オブジェクトの種類 @test(sake::guests d2dfact::the_default_host_matches_windows)
    const fn class(&self) -> Class {
        match self {
            Object::Factory => Class::Factory,
            Object::Made(_, body) => body.class(),
            Object::Sink(_) => Class::Sink,
            Object::Device(_) => Class::Device,
            Object::Owned(_, thing) => thing.class(),
            Object::Renderer(_) => Class::Renderer,
        }
    }

    /// 消えるときに返す、Map 中の画素の区画。
    ///
    /// # 契約
    /// - 後: Map 中のビットマップだけが区画を持つ @test(sake::guests d2dmap::the_default_host_matches_windows)
    pub(super) const fn block(&self) -> Option<u32> {
        match self {
            Object::Owned(_, Thing::Bitmap(bitmap)) => bitmap.mapped,
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => None,
        }
    }

    /// 参照を持つ dxgi のオブジェクトと、持つ参照の数。
    ///
    /// # 契約
    /// - 後: 装置は元にした Direct3D 11 の装置を一つ、面のビットマップは面の資源を [`SURFACE_REFS`] つ。他の物は `None` @kani(d2d_objects_hold_their_parts) @test(sake::guests d2ddevice::the_default_host_matches_windows) @test(sake::guests d2dsurface::the_default_host_matches_windows)
    pub(super) fn outside(&self) -> Option<(Id, u32)> {
        match self {
            Object::Device(device) => device.source.map(|source| (source, 1)),
            Object::Owned(_, Thing::Shared(shared)) => Some((shared.surface, SURFACE_REFS)),
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_) => None,
        }
    }

    /// 消えるときに Release を呼ぶ、呼んだプログラムのオブジェクト。
    ///
    /// # 契約
    /// - 後: 描画先は [`Target::returns`]、描画の設定を持つ描画の状態は設定の Release、他は無し @test(sake::guests d2dparams::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    fn returns(&self) -> Vec<u32> {
        match self {
            Object::Owned(_, Thing::Target(target)) => returns(target),
            Object::Made(_, Body::Block(_, params)) if *params != 0 => vec![*params],
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => Vec::new(),
        }
    }

    /// 装置の参照を分け持つ描画先なら、その装置。
    ///
    /// # 契約
    /// - 後: [`Place::shares_device`] の描画先の装置 @test(sake::guests d2dnewiid::the_default_host_matches_windows)
    fn shares(&self) -> Option<u32> {
        match self {
            Object::Owned(device, Thing::Target(target)) => target.place.shares_device().then_some(*device),
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => None,
        }
    }

    /// 参照を一つずつ持つオブジェクトのポインタ (持つ参照の数だけ並ぶ)。
    ///
    /// # 契約
    /// - 後: 工場の作った物は工場、続けて元の図形を並びの順に。口は道、装置は工場、装置の物は装置と [`Thing::holds`] @kani(d2d_factory_objects_hold_their_parts) @kani(d2d_objects_hold_their_parts) @test(sake::guests d2dfact::the_default_host_matches_windows)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            Object::Factory | Object::Renderer(_) => Vec::new(),
            Object::Sink(held) | Object::Device(Device { factory: held, .. }) => vec![*held],
            Object::Owned(device, thing) => {
                let mut held = vec![*device; thing.device_refs()];
                held.extend(thing.holds());
                held
            }
            Object::Made(factory, Body::Group(group)) => core::iter::once(*factory).chain(group.sources.iter().copied()).collect(),
            Object::Made(factory, Body::Transformed(source, _)) => vec![*factory, *source],
            Object::Made(factory, Body::Rectangle(_) | Body::Rounded(_) | Body::Ellipse(_) | Body::Path(..) | Body::Stroke(_) | Body::Block(..)) => vec![*factory],
        }
    }
}
