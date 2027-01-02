use crate::held::Backing;
use proptest::prelude::*;
use sake_vector::real::Real;
use crate::lists::{List, Lists};
use crate::References;
use crate::cases::E_INVALIDARG;
use sake_d3d11_core::lives::{Kind, Objects};
use sake_ordered::BTreeMap;
use sake_vector::form::{DPI, PREMULTIPLIED};
use sake_winapi::args::{ComObject, DataLength, Span};
use sake_winapi::step::Operation;

use super::*;
use crate::canvases::Place;
use crate::made::Factories;
use crate::surface::{Asked, TARGET};
use crate::tests::{put, words};

/// 表の番号を一つ作るための種類。
struct Outer;

impl Kind for Outer {
    fn holding(&self) -> Vec<Id> {
        Vec::new()
    }
}

fn id() -> Id {
    Objects::default().place(Outer, Vec::new(), Vec::new()).unwrap()
}

/// 1 番地が文脈、2 番地が描けるビットマップ、3 番地が普通のビットマップ、7 番地が装置。
struct World {
    target: Target,
    source: Id,
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 1).then_some(&mut self.target)
    }
}

impl Factories for World {
    fn is_factory(&self, at: u32) -> bool {
        at == 9
    }

    fn geometry_factory(&self, _at: u32) -> Option<u32> {
        None
    }
}

impl References for World {
    fn add_ref(&mut self, _at: u32) -> Result<u32, Halt> {
        Ok(1)
    }
}

impl Lists for World {
    fn list(&mut self, _at: u32) -> Option<&mut List> {
        None
    }

    fn unpin(&mut self, _at: u32) {}
}

impl Surfaces for World {
    fn maker(&self, _at: u32) -> Option<u32> {
        Some(7)
    }

    fn source(&mut self, _device: u32) -> Result<Option<Id>, NotDevice> {
        Ok(Some(self.source))
    }

    fn original(&self, _at: u32) -> Option<super::Original> {
        None
    }

    fn bitmap_at(&self, at: u32) -> Option<Backing<Shared>> {
        let held = Shared { surface: self.source, pixels: [8, 4], format: Format { code: 87, alpha: PREMULTIPLIED }, dots: [DPI; 2], options: TARGET };
        match at {
            2 => Some(Backing::Surface(held)),
            3 => Some(Backing::Own),
            _ => None,
        }
    }
}

fn world() -> (World, BTreeMap<u32, u8>) {
    let target = Target::new(9, Place::Context, ([0, 0], Format { code: 0, alpha: 0 }), [DPI; 2]);
    (World { target, source: id() }, (0x100..0x200).map(|at| (at, 0)).collect())
}

fn surfacing<'a>(world: &'a mut World, memory: &'a mut BTreeMap<u32, u8>) -> Surfacing<'a> {
    Surfacing { objects: world, guest: Guest::sole(memory) }
}

#[test]
fn a_surface_bitmap_is_made() {
    let (mut world, mut memory) = world();
    let args = (ComObject(1), ComObject(5), Va::new(0), Va::new(0x180));
    let Ok(Step::Ask(Wanting::Find { surface: 5, source }, next)) = CreateBitmapFromSurface::start(surfacing(&mut world, &mut memory), args) else { panic!("面を調べる") };
    assert_eq!(source, Some(world.source));
    let found = Found { id: world.source, pixels: [8, 4], format: 87, bind: 0x28 };
    let Ok(Step::Ask(Wanting::Make { held, retain: true, .. }, next)) = CreateBitmapFromSurface::resume(surfacing(&mut world, &mut memory), next, Replied::Found(found)) else { panic!("作る") };
    assert_eq!((held.pixels, held.options), ([8, 4], TARGET));
    assert_eq!(CreateBitmapFromSurface::resume(surfacing(&mut world, &mut memory), next, Replied::Word(0x2000)), done(S_OK));
    assert_eq!(words(&mut memory, 0x180, 1), [0x2000]);
}

#[test]
fn an_own_bitmap_is_measured_only_as_a_target() {
    let (mut world, mut memory) = world();
    let asked = Asked { format: 87, alpha: 1, options: TARGET };
    put(&mut memory, 0x100, &[asked.format, asked.alpha, DPI.bits(), DPI.bits(), asked.options, 0]);
    let args = (ComObject(1), Span(8), Span(4), Va::new(0), DataLength(0), Va::new(0x100), Va::new(0x180));
    let Ok(Step::Ask(Wanting::Own { pixels: [8, 4], format: 87, .. }, next)) = CreateOwnBitmap::start(surfacing(&mut world, &mut memory), args) else { panic!("面を作る") };
    let surface = Replied::Surface(world.source);
    let made = CreateOwnBitmap::resume(surfacing(&mut world, &mut memory), next, surface);
    assert!(matches!(made, Ok(Step::Ask(Wanting::Make { retain: false, .. }, _))));
    put(&mut memory, 0x110, &[4]);
    assert!(CreateOwnBitmap::start(surfacing(&mut world, &mut memory), args).is_err());
    put(&mut memory, 0x110, &[0]);
    let plain = CreateOwnBitmap::start(surfacing(&mut world, &mut memory), args);
    assert!(matches!(plain, Ok(Step::Ask(Wanting::Plain { maker: 1, .. }, _))));
}

#[test]
fn a_surface_is_handed_back() {
    let (mut world, mut memory) = world();
    let handed = GetSurface::start(surfacing(&mut world, &mut memory), (ComObject(2), Va::new(0x180)));
    assert_eq!(handed, Ok(Step::Ask(Wanting::Hand(world.source), Surfaced::Writing { out: 0x180 })));
    assert!(GetSurface::start(surfacing(&mut world, &mut memory), (ComObject(3), Va::new(0x180))).is_err());
}

#[test]
fn a_context_takes_a_new_target() {
    let (mut world, mut memory) = world();
    let zero = Replied::Word(0);
    let settle = SetTarget::start(surfacing(&mut world, &mut memory), (ComObject(1), ComObject(2)));
    let Ok(Step::Ask(Wanting::Settle(1), next)) = settle else { panic!("画素にする") };
    let Ok(Step::Ask(Wanting::Retain(2), next)) = SetTarget::resume(surfacing(&mut world, &mut memory), next, zero) else { panic!("参照を持つ") };
    assert_eq!(SetTarget::resume(surfacing(&mut world, &mut memory), next, zero), done(0));
    assert_eq!((world.target.pixels, world.target.place.clone()), ([8, 4], Place::Bound(2)));
    let off = SetTarget::start(surfacing(&mut world, &mut memory), (ComObject(1), ComObject(0)));
    let Ok(Step::Ask(_, next)) = off else { panic!("画素にする") };
    let release = SetTarget::resume(surfacing(&mut world, &mut memory), next, zero);
    assert_eq!(release, Ok(Step::Ask(Wanting::Release(2), Surfaced::Released)));
}

#[test]
fn a_context_is_made_on_a_surface() {
    let (mut world, mut memory) = world();
    let args = (ComObject(5), Va::new(0), Va::new(0x180));
    let Ok(Step::Ask(Wanting::Source(5), next)) = CreateContextAlone::start(surfacing(&mut world, &mut memory), args) else { panic!("装置を調べる") };
    let gone = CreateContextAlone::resume(surfacing(&mut world, &mut memory), next, Replied::Source(None));
    assert_eq!(gone, done(E_INVALIDARG));
    let source = Replied::Source(Some(world.source));
    let Ok(Step::Ask(Wanting::Find { surface: 5, .. }, next)) = CreateContextAlone::resume(surfacing(&mut world, &mut memory), next, source) else { panic!("面を調べる") };
    let found = Found { id: world.source, pixels: [8, 4], format: 87, bind: 0x28 };
    let Ok(Step::Ask(Wanting::Build(made), _)) = CreateContextAlone::resume(surfacing(&mut world, &mut memory), next, Replied::Found(found)) else { panic!("作る") };
    assert_eq!((made.maker, made.dots, made.shown.map(|(_, options)| options)), (None, [DPI; 2], Some(TARGET)));
    let other = CreateSurfaceTarget::start(surfacing(&mut world, &mut memory), (ComObject(1), ComObject(5), Va::new(0x100), Va::new(0x180)));
    assert!(other.is_err());
}

proptest! {
    /// 記述の判断を、欄ごとに並べた表と比べる。
    #[test]
    fn sharing_descriptions_are_judged(code in prop::sample::select(vec![0_u32, 87, 28]), alpha in 0..4_u32, across in prop::sample::select(vec![0.0_f32, 192.0]), down in prop::sample::select(vec![0.0_f32, 96.0])) {
        let answer = super::wished(Format { code: 87, alpha: 1 }, super::Described { format: sake_vector::form::Requested { code, alpha }, across: across.to_bits(), down: down.to_bits() });
        let expected = match (code, alpha, across > 0.0, down > 0.0) {
            (28, ..) => Some(super::Wish::Turned(Refused::Argument)),
            (_, 2, ..) => Some(super::Wish::Turned(Refused::PixelFormat)),
            (_, 3, ..) => None,
            (_, _, false, false) => Some(super::Wish::Dots(None)),
            (_, _, true, true) => Some(super::Wish::Dots(Some([Real::of(across), Real::of(down)]))),
            _ => Some(super::Wish::Turned(Refused::Argument)),
        };
        prop_assert_eq!(answer, expected);
    }
}
