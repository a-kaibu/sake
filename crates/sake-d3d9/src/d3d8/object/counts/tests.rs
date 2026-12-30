//! 表の渡し方の試験: 装置が消えると、装置の面と据えた物が段の面まで、領域と共に一度ずつ返る。

use sake_ordered::BTreeMap;

use crate::d3d8::D3d8;
use crate::d3d8::buffer::Buffer;
use sake_d3d9_core::d3d8::chain::Chain;
use crate::d3d8::image::{Image, Place, Shape};
use crate::d3d8::object::{Kind, Level, Object};
use crate::d3d8::texture::{Layout, Texture};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake::guest::Va;
use sake_d3d9_core::common::lives::{Freed, Refused, pin, release, unpin};

/// 工場と装置の番地。
const FACTORY: u32 = 0x100;
const DEVICE: u32 = 0x200;

/// 装置の資源の種類。
#[derive(Clone, Copy, Debug)]
enum Thing {
    /// 中身がゲストのメモリにある面。
    Surface,
    /// 段の面を渡した数のあるテクスチャ。
    Texture(u32),
    /// 頂点のバッファ。
    Vertices,
}

fn things() -> impl Strategy<Value = Vec<(Thing, u32)>> {
    let thing = prop_oneof![Just(Thing::Surface), (0..4u32).prop_map(Thing::Texture), Just(Thing::Vertices)];
    proptest::collection::vec((thing, 1..4u32), 0..8)
}

fn put(d3d: &mut D3d8, addr: u32, owner: Option<u32>, refs: u32, kind: Kind) {
    d3d.objects.insert(addr, Object { refs, pins: 0, owner, private: BTreeMap::new(), priority: 0, kind });
}

/// `at` 番目の資源の番地。領域は 0x40、段の面は 0x80 から後ろ。
fn spot(at: usize) -> u32 {
    u32::try_from(at).expect("少ない資源").saturating_mul(0x100).saturating_add(0x1000)
}

/// `thing` を `addr` に、装置の参照を持たない物として置き、返るはずの物を並べる。
fn place(d3d: &mut D3d8, addr: u32, thing: Thing) -> Vec<Freed<Va>> {
    let base = Va::new(addr.saturating_add(0x40));
    let mut expected = vec![Freed::Object(addr), Freed::Memory(base)];
    let kind = match thing {
        Thing::Surface => Kind::Surface(Image::new(Shape { format: 21, usage: 0, pool: 0, samples: 0, width: 1, height: 1, depth: 1 }, Place::Guest(base))),
        Thing::Vertices => Kind::Vertices(Buffer { usage: 0, pool: 0, length: 16, form: 0, base }),
        Thing::Texture(levels) => {
            let mut handed = BTreeMap::new();
            for index in 0..levels {
                let level = addr.saturating_add(0x80).saturating_add(index);
                let place = usize::try_from(index).expect("小さい数");
                put(d3d, level, None, 0, Kind::Level(Level { texture: addr, index: place }));
                handed.insert(place, level);
                expected.push(Freed::Object(level));
            }
            Kind::Texture(Texture { layout: Layout::Flat, levels, images: Vec::new(), memory: Some(base), lod: 0, dirty: Vec::new(), handed })
        }
    };
    put(d3d, addr, Some(DEVICE), 0, kind);
    expected
}

/// 工場と、参照が一つの装置。
fn world() -> D3d8 {
    let mut d3d = D3d8::default();
    put(&mut d3d, FACTORY, None, 2, Kind::Factory);
    put(&mut d3d, DEVICE, Some(FACTORY), 1, Kind::Device(Box::default()));
    d3d
}

/// 返した物の、順によらない並び。
fn listed(freed: Vec<Freed<Va>>) -> Vec<(bool, u32)> {
    let mut all: Vec<(bool, u32)> = freed.into_iter().map(|freed| match freed {
        Freed::Memory(base) => (true, base.get()),
        Freed::Object(addr) => (false, addr),
    }).collect();
    all.sort_unstable();
    all
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 装置の終わりの参照を手放すと、据えたままの物も全て消え、工場の参照が一つ減る。
    #[test]
    fn a_dying_device_takes_its_family(things in things()) {
        let mut d3d = world();
        let mut expected = vec![Freed::Object(DEVICE)];
        for (at, (thing, pins)) in things.into_iter().enumerate() {
            expected.extend(place(&mut d3d, spot(at), thing));
            for _ in 0..pins {
                pin(&mut d3d, spot(at)).expect("在る物");
            }
        }
        let (left, cleanup) = release(&mut d3d, DEVICE).expect("在る装置");
        prop_assert_eq!(left, 0);
        prop_assert_eq!(listed(cleanup.into_order()), listed(expected));
        prop_assert_eq!(d3d.objects.keys().copied().collect::<Vec<u32>>(), vec![FACTORY]);
        prop_assert_eq!(d3d.objects.get(&FACTORY).unwrap().refs, 1);
    }

    /// 追加のスワップチェーンが消えると、留めていた裏の面だけが共に消える。装置に据えた面は残る。
    #[test]
    fn a_dying_chain_lets_its_backs_go(aimed in any::<[bool; 3]>()) {
        let mut d3d = world();
        let backs: Vec<u32> = (0..aimed.len()).map(spot).collect();
        let mut expected = vec![Freed::Object(0x300)];
        for (back, aimed) in backs.iter().zip(aimed) {
            let freed = place(&mut d3d, *back, Thing::Surface);
            pin(&mut d3d, *back).expect("在る面");
            if aimed {
                pin(&mut d3d, *back).expect("在る面");
            } else {
                expected.extend(freed);
            }
        }
        let mut chain = Chain::default();
        chain.backs.clone_from(&backs);
        put(&mut d3d, 0x300, Some(DEVICE), 1, Kind::Chain(chain));
        d3d.objects.get_mut(&DEVICE).expect("装置").refs = 2;
        let (left, cleanup) = release(&mut d3d, 0x300).expect("在るスワップチェーン");
        prop_assert_eq!((left, d3d.objects.get(&DEVICE).unwrap().refs), (0, 1));
        prop_assert_eq!(listed(cleanup.into_order()), listed(expected));
        for (back, aimed) in backs.iter().zip(aimed) {
            prop_assert_eq!(d3d.objects.contains_key(back), aimed);
        }
        for (back, _) in backs.iter().zip(aimed).filter(|(_, aimed)| *aimed) {
            prop_assert!(unpin(&mut d3d, *back).is_ok());
            prop_assert_eq!(unpin(&mut d3d, *back).err(), Some(Refused::Missing));
        }
    }
}
