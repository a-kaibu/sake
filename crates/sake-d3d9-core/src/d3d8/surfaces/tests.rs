//! 面を渡す方法を、テクスチャと装置とスワップチェーンの小さな表で動かす。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Index, ValueType};
use sake_winapi::guest::Va;

use super::*;
use crate::common::D3D_OK;
use crate::common::lives::{Refused, Remains};
use crate::common::table::{Object, Table};
use crate::d3d8::image::Shape;
use crate::d3d8::query::Pictured;
use crate::d3d8::resource::tests::{AT, World};
use crate::d3d8::words::read_words;

const TEXTURE: ComObject = ComObject(2);
const DEVICE: ComObject = ComObject(3);
const CHAIN: ComObject = ComObject(4);
const BACK: u32 = 5;
const MADE: u32 = 6;
const OUT: Va = Va::new(AT);

enum Held {
    Texture { layout: Layout, levels: u32, handed: BTreeMap<usize, u32>, lod: u32 },
    Level,
    Device(Vec<u32>),
    Chain(Vec<u32>),
    Surface,
}

impl Counting<Vec<u8>> for Held {
    fn part_of(&self) -> Option<u32> {
        matches!(self, Held::Level).then_some(TEXTURE.0)
    }

    fn remains(self, _: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        Ok(Remains::nothing())
    }
}

impl Shaped for Held {
    fn textured(&mut self) -> Option<Textured<'_>> {
        match self {
            Held::Texture { layout, levels, lod, .. } => Some(Textured { layout: *layout, levels: *levels, lod }),
            Held::Level | Held::Device(_) | Held::Chain(_) | Held::Surface => None,
        }
    }

    fn level_shape(&self, _: usize) -> Option<Shape> {
        None
    }

    fn pictured(&self) -> Pictured {
        Pictured::Other
    }
}

impl Handing for Held {
    fn handed(&self, index: usize) -> Option<u32> {
        match self {
            Held::Texture { handed, .. } => handed.get(&index).copied(),
            Held::Level | Held::Device(_) | Held::Chain(_) | Held::Surface => None,
        }
    }

    fn device_backs(&self) -> Option<&[u32]> {
        match self {
            Held::Device(backs) => Some(backs),
            Held::Texture { .. } | Held::Level | Held::Chain(_) | Held::Surface => None,
        }
    }

    fn chain_backs(&self) -> Option<&[u32]> {
        match self {
            Held::Chain(backs) => Some(backs),
            Held::Texture { .. } | Held::Level | Held::Device(_) | Held::Surface => None,
        }
    }
}

fn world(layout: Layout) -> World<Held> {
    let texture = Held::Texture { layout, levels: 3, handed: BTreeMap::new(), lod: 0 };
    World::over([
        (TEXTURE.0, Object::new(1, None, texture)),
        (DEVICE.0, Object::new(1, None, Held::Device(vec![BACK]))),
        (CHAIN.0, Object::new(1, None, Held::Chain(vec![BACK]))),
        (BACK, Object::new(0, None, Held::Surface)),
    ])
}

/// 頼みを済ませて続ける。
fn made(world: &mut World<Held>, step: Result<Step<NewFace, Va>, Halt>) -> Option<usize> {
    let Ok(Step::Ask(NewFace { index, .. }, out)) = step else {
        return None;
    };
    world.objects.insert(MADE, Object::new(0, None, Held::Level));
    if let Some(Held::Texture { handed, .. }) = world.objects.get_mut(&TEXTURE.0).map(|object| &mut object.kind) {
        handed.insert(index, MADE);
    }
    GetSurface::<Held, ByLevel>::resume(world.lent(), out, MADE).expect("渡す");
    Some(index)
}

fn written(world: &mut World<Held>) -> [u32; 1] {
    read_words(&mut world.lent().guest, OUT).expect("読める番地")
}

fn refs(world: &World<Held>, at: u32) -> Option<u32> {
    world.objects.get(&at).map(|object| object.refs)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_level_is_handed_once(level in 0u32..3) {
        let mut world = world(Layout::Flat);
        let step = GetSurface::<Held, ByLevel>::start(world.lent(), (TEXTURE, Index(level), OUT));
        prop_assert_eq!(made(&mut world, step), usize::try_from(level).ok());
        prop_assert_eq!(written(&mut world), [MADE]);
        let again = GetSurface::<Held, ByLevel>::start(world.lent(), (TEXTURE, Index(level), OUT));
        prop_assert_eq!(again, Ok(Step::Done(Answer::new(D3D_OK))));
        prop_assert_eq!(refs(&world, TEXTURE.0), Some(3));
    }

    #[test]
    fn a_missing_level_writes_null(level in 3u32..100, face in 6u32..100) {
        let mut world = world(Layout::Cube);
        let invalid = Ok(Step::Done(Answer::new(INVALIDCALL)));
        prop_assert_eq!(GetSurface::<Held, ByFace>::start(world.lent(), (TEXTURE, ValueType(0), Index(level), OUT)), invalid);
        prop_assert_eq!(GetSurface::<Held, ByFace>::start(world.lent(), (TEXTURE, ValueType(face), Index(0), OUT)), Ok(Step::Done(Answer::new(INVALIDCALL))));
        prop_assert_eq!(written(&mut world), [0]);
        let step = GetSurface::<Held, ByFace>::start(world.lent(), (TEXTURE, ValueType(5), Index(2), OUT));
        prop_assert_eq!(made(&mut world, step), Some(17));
    }

    #[test]
    fn a_missing_back_buffer(index in 1u32..100) {
        let mut world = world(Layout::Flat);
        prop_assert_eq!(get_back_buffer(world.lent(), (DEVICE, Index(0), ValueType(0), OUT)), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(get_chain_back_buffer(world.lent(), (CHAIN, Index(0), ValueType(0), OUT)), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(refs(&world, BACK), Some(2));
        prop_assert_eq!(get_chain_back_buffer(world.lent(), (CHAIN, Index(index), ValueType(0), OUT)), Ok(Answer::new(INVALIDCALL)));
        prop_assert_eq!(written(&mut world), [BACK]);
        prop_assert_eq!(get_back_buffer(world.lent(), (DEVICE, Index(index), ValueType(0), OUT)), Ok(Answer::new(INVALIDCALL)));
        prop_assert_eq!(written(&mut world), [0]);
        prop_assert_eq!(get_back_buffer(world.lent(), (CHAIN, Index(0), ValueType(0), OUT)), Err(not_object()));
    }
}
