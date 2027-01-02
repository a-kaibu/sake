//! 矩形の収め方と引き伸ばしの性質。一画素ずつ式を書き下した素直な写しと比べる。

use super::{FromChain, FromDevice, Present, Presenter};
use sake_ordered::BTreeMap;
use sake_user32_core::windows::Windows;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};
use crate::common::INVALIDCALL;
use crate::common::table::Object;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::chain::{Chain, Chained, DEVICELOST};
use crate::d3d8::fixed::tests::{DEVICE, Thing};
use crate::d3d8::image::POOL_DEFAULT;
use crate::d3d8::lock::tests::{Face, SURFACE, world};
use crate::d3d8::resource::Resourcing;
use crate::d3d8::resource::tests::AT;
use crate::d3d8::update::Layout;
use sake_raster::geom::Size;
use super::{placed, takes_rects};
use crate::common::stretching::{Presented, Span, edges};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};

/// 面の内外にまたがりうる矩形。
fn rect() -> impl Strategy<Value = [i32; 4]> {
    [-12..20i32, -12..20i32, -12..20i32, -12..20i32]
}

fn size_of((width, height): (u32, u32)) -> Size<u32> {
    Size { width, height }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn placed_spans_stay_inside(source in option::of(rect()), target in option::of(rect()), surface in (1..16u32, 1..16u32), client in (1..16u32, 1..16u32)) {
        let empty = |rect: Option<[i32; 4]>| rect.is_some_and(|[left, top, right, bottom]| left >= right || top >= bottom);
        let got = placed(Presented { source, target, surface: size_of(surface), client: size_of(client) });
        prop_assert!(got.is_none() || !(empty(source) || empty(target)));
        if let Some((across, down)) = got {
            let inside = |span: Span, limit: u32| 0 <= span.start && span.start < span.end && span.end <= i64::from(limit);
            prop_assert!(inside(across.from, surface.0) && inside(down.from, surface.1));
            prop_assert!(inside(across.to, client.0) && inside(down.to, client.1));
        }
    }
}

/// Windows の記録 (guest/d3d8flip.golden) の、切った矩形。
#[test]
fn clipped_rects_match_windows() {
    let got = |source, target| placed(Presented { source, target, surface: size_of((320, 240)), client: size_of((320, 240)) }).map(edges);
    assert_eq!(got(Some([-33, -17, 101, 59]), Some([0, 0, 200, 150])), Some([[0, 0, 101, 59], [49, 33, 200, 150]]));
    assert_eq!(got(Some([400, 0, 500, 100]), None), None);
    assert_eq!(got(None, Some([0, 300, 100, 400])), None);
    assert_eq!(got(Some([-50, -50, 0, 0]), None), None);
    // 窓を先に切るので、裏の面を先に切る場合の 21 ではなく 22 から描く。
    assert_eq!(got(Some([-37, -29, 251, 199]), Some([-19, -41, 300, 260])).map(|[_, [left, ..]]| left), Some(22));
    assert_eq!(got(Some([-1000, 0, 1, 240]), None), Some([[0, 0, 1, 240], [319, 0, 320, 240]]));
}

#[test]
fn only_copies_and_one_discarded_back_take_rects() {
    assert_eq!([1, 2, 3, 4].map(|swap| takes_rects(swap, 1)), [true, false, true, true]);
    assert_eq!([1, 2].map(|swap| takes_rects(swap, 2)), [false, false]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 矩形を使えるのは、写す出し方と、裏の面が一つの DISCARD だけ。
    #[test]
    fn rectangles_need_a_copy_or_one_back_buffer(swap in 1..5u32, backs in 0..4usize) {
        prop_assert_eq!(takes_rects(swap, backs), swap >= 3 || (swap == 1 && backs == 1));
    }
}

impl Chained for Face {
    fn device_chain(&self) -> Option<(&Chain, bool)> {
        match self {
            Face::Device(Thing::Device(unit)) => Some((&unit.chain, unit.lost)),
            Face::Device(_) | Face::Buffer(_) | Face::Texture { .. } | Face::Level | Face::Surface(_) => None,
        }
    }

    fn swap_chain(&self) -> Option<&Chain> {
        None
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_a_usable_request_reaches_the_window(swap in 1u32..=4, lost in any::<bool>(), source in any::<bool>(), region in any::<bool>()) {
        let mut world = world(Layout::Flat, POOL_DEFAULT);
        let chain = Chain { backs: vec![SURFACE.0], window: 7, swap, front: 0 };
        let mut thing = Thing::device();
        if let Thing::Device(unit) = &mut thing {
            (unit.chain, unit.lost) = (chain, lost);
        }
        world.objects.insert(DEVICE.0, Object::new(1, None, Face::Device(thing)));
        let (mut full, windows) = (BTreeMap::new(), Windows::default());
        let args = (DEVICE, Va::new(if source { AT } else { 0 }), Va::new(0), Hwnd(0), Va::new(u32::from(region)));
        let Resourcing { objects, guest } = world.lent();
        let step = Present::<Face, FromDevice>::start(Presenter { objects, full: &mut full, windows: &windows, guest }, args);
        let unusable = region || (source && swap == 2);
        match step {
            Ok(Step::Done(answer)) => prop_assert_eq!(Some(answer.value), if lost { Some(DEVICELOST) } else { unusable.then_some(INVALIDCALL) }),
            Ok(Step::Ask(..)) => prop_assert!(false, "窓が無いのに出した"),
            Err(halt) => prop_assert_eq!((halt, lost || unusable), (Halt::Refused(D3d8Case::WindowMissing.into()), false)),
        }
        let Resourcing { objects, guest } = world.lent();
        let step = Present::<Face, FromChain>::start(Presenter { objects, full: &mut full, windows: &windows, guest }, args);
        prop_assert!(matches!(step, Err(Halt::Refused(_))));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_front_follows_the_backs(backs in vec(1u32..100, 0..4), front in 0u32..3) {
        let chain = Chain { backs: backs.clone(), window: 0, swap: 0, front };
        let mut expected = backs;
        if front != 0 {
            expected.push(front);
        }
        prop_assert_eq!(chain.surfaces().collect::<Vec<_>>(), expected);
    }
}
