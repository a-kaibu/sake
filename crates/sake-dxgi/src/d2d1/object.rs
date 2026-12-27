//! Direct2D のオブジェクトの種類と状態、参照の数、IUnknown の方法。
//!
//! 工場の作った物は工場の参照を一つ、図形の集まりと変換した図形は元の図形の参照を (同じ図形でも並びの数だけ)、口は道の参照を一つ持ち、
//! 消えるときに返す (guest/d2dfact.golden の *.refs と *.release)。描画先の作った物は、作った描画先でなく、描画先の装置を持つ。

use sake_save::Save;
use super::layout;
use super::bitmap::Bitmap;
use super::brush::{Linear, Solid, Stops};
use super::brush::radial::RadialBrush;
use super::device::Device;
use super::figure::Outline;
use sake_d2d1_core::interfaces::Class;
use super::path::Path;
use super::stroke::Stroke;
use super::surface::{SURFACE_REFS, Shared};
use super::target::{Place, Target};
use sake::win::series::Method;
use sake_d3d11_core::lives::Id;
use sake_vector::real::Real;

mod unknown;
mod lookup;
pub(super) use unknown::{answering, wanted_iid, query_interface, add_ref, release};
pub(super) use lookup::{stranger, given, made, thing, maker, create, hand_over};

/// 図形の集まり。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Group {
    /// 塗り方 (D2D1_FILL_MODE)。
    #[save(1)]
    pub(super) mode: u32,
    /// 元の図形のポインタ。
    #[save(2)]
    pub(super) sources: Vec<u32>,
}

/// 工場の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Body {
    /// 長方形 (左、上、右、下)。
    #[save(1)]
    Rectangle(#[save(1)] [Real; 4]),
    /// 角の丸い長方形 (長方形と、横と縦の半径)。
    #[save(2)]
    Rounded(#[save(1)] [Real; 6]),
    /// 楕円 (中心と、横と縦の半径)。
    #[save(3)]
    Ellipse(#[save(1)] [Real; 4]),
    /// 図形の集まり。
    #[save(4)]
    Group(#[save(1)] Group),
    /// 変換した図形: 元の図形のポインタと行列。
    #[save(5)]
    Transformed(#[save(1)] u32, #[save(2)] [Real; 6]),
    /// 道と、口が受けた輪郭。
    #[save(6)]
    Path(#[save(1)] Path, #[save(2)] Outline),
    /// 線の書式。
    #[save(7)]
    Stroke(#[save(1)] Stroke),
    /// 描画の状態 (D2D1_DRAWING_STATE_DESCRIPTION の 12 語) と、持つ描画の設定 (無ければ 0)。設定の参照を一つ持つ。
    #[save(8)]
    Block(#[save(1)] [u32; 12], #[save(2, absent = 0)] u32),
}

/// オブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Object {
    /// 工場。
    #[save(1)]
    Factory,
    /// 工場 (ポインタ) の作った物。
    #[save(2)]
    Made(#[save(1)] u32, #[save(2)] Body),
    /// 道 (ポインタ) の口。
    #[save(3)]
    Sink(#[save(1)] u32),
    /// 装置。描画先の作る物が同じ装置の物かを決める。
    #[save(4)]
    Device(#[save(1)] Device),
    /// 装置 (ポインタ) に属する物。
    #[save(5)]
    Owned(#[save(1)] u32, #[save(2)] Thing),
    /// レイアウトを描く間だけ生きる描き手。描画先とブラシのポインタと、画素に揃えないか。
    #[save(6)]
    Renderer(#[save(1)] layout::Painter),
}

/// 描画先と、描画先の作った物の種類と状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Thing {
    /// 描画先。
    #[save(1)]
    Target(#[save(1)] Box<Target>),
    /// ビットマップ。
    #[save(2)]
    Bitmap(#[save(1)] Bitmap),
    /// 単色のブラシ。
    #[save(3)]
    Solid(#[save(1)] Solid),
    /// 線形グラデーションのブラシ。
    #[save(4)]
    Linear(#[save(1)] Linear),
    /// 色の並び。
    #[save(5)]
    Stops(#[save(1)] Stops),
    /// DXGI の面のビットマップ。
    #[save(6)]
    Shared(#[save(1)] Shared),
    /// 円形グラデーションのブラシ。
    #[save(7)]
    Radial(#[save(1)] RadialBrush),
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
                Place::Context | Place::Bound(_) => Class::Context,
            },
            Thing::Bitmap(_) | Thing::Shared(_) => Class::Bitmap,
            Thing::Solid(_) => Class::Solid,
            Thing::Linear(_) => Class::Linear,
            Thing::Radial(_) => Class::Radial,
            Thing::Stops(_) => Class::Stops,
        }
    }

    /// 属する装置の参照を幾つ持つか。
    ///
    /// # 契約
    /// - 後: 描画先は持っている数、他は 1 @kani(d2d_places) @test(sake::guests d2dunset::the_default_host_matches_windows)
    fn device_refs(&self) -> usize {
        match self {
            Thing::Target(target) => sake::guest::host_len(target.device_refs),
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::Stops(_) | Thing::Shared(_) => 1,
        }
    }

    /// 装置の他に、参照を一つずつ持つオブジェクトのポインタ。
    ///
    /// # 契約
    /// - 後: 描画先は工場を二つと、描く先のビットマップを二つ (文脈の描く先は一つ)。グラデーションのブラシは色の並び @kani(d2d_device_objects_hold_their_parts) @kani(d2d_linear_brushes_hold_their_stops) @kani(d2d_radial_brushes_hold_their_stops) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    fn holds(&self) -> Vec<u32> {
        match self {
            Thing::Target(target) => match (&target.place, target.place.bitmap()) {
                (Place::Bound(bitmap), _) => vec![target.factory, target.factory, *bitmap],
                (_, Some(bitmap)) => vec![target.factory, target.factory, bitmap, bitmap],
                (_, None) => vec![target.factory; 2],
            },
            Thing::Linear(linear) => vec![linear.stops],
            Thing::Radial(radial) => vec![radial.stops],
            Thing::Bitmap(_) | Thing::Solid(_) | Thing::Stops(_) | Thing::Shared(_) => Vec::new(),
        }
    }
}

impl Group {
    /// 並びの `at` 番目の図形のポインタ。
    ///
    /// # 契約
    /// - 拒む: 並びの後なら `None`
    /// - 後: 並びの図形のポインタ @kani(d2d_group_sources)
    pub(super) fn source(&self, at: u32) -> Option<u32> {
        usize::try_from(at).ok().and_then(|at| self.sources.get(at)).copied()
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

    /// 消えるときに参照を返すゲストのオブジェクトの呼び出し。
    ///
    /// # 契約
    /// - 後: 描画先は [`Target::returns`]、描画の設定を持つ描画の状態は設定の Release、他は無し @test(sake::guests d2dparams::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    fn returns(&self) -> Vec<Method> {
        match self {
            Object::Owned(_, Thing::Target(target)) => target.returns(),
            Object::Made(_, Body::Block(_, params)) if *params != 0 => vec![Method::release(*params)],
            Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_) => Vec::new(),
        }
    }

    /// 装置の参照を分け持つ描画先なら、その装置。分け持つ 2 を自分の数に入れて保存した前の版の描画先は含めない。
    ///
    /// # 契約
    /// - 後: [`Place::shares_device`] の描画先で、持つ装置の参照が [`Place::DEVICE_REFS`] のものの装置 @test(sake::guests d2dnewiid::the_default_host_matches_windows)
    fn shares(&self) -> Option<u32> {
        match self {
            Object::Owned(device, Thing::Target(target)) => (target.place.shares_device() && target.device_refs == Place::DEVICE_REFS).then_some(*device),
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
