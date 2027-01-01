use sake_ordered::BTreeMap;
use sake_vector::form::PREMULTIPLIED;

use sake_winapi::args::Flags;

use super::*;
use crate::canvases::Occlusion;
use crate::tests::{put, words};

/// 1 番地が工場、2 番地が描画先の模型。
struct World(Target);

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 2).then_some(&mut self.0)
    }
}

impl Factories for World {
    fn is_factory(&self, at: u32) -> bool {
        at == 1
    }

    fn geometry_factory(&self, _at: u32) -> Option<u32> {
        None
    }
}

fn world(place: Place) -> (World, BTreeMap<u32, u8>) {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    (World(Target::new(1, place, ([4, 4], format), [DPI; 2])), (0x100..0x200).map(|at| (at, 0)).collect())
}

fn hosted<'a>(world: &'a mut World, memory: &'a mut BTreeMap<u32, u8>) -> Hosted<'a> {
    Hosted { objects: world, guest: Guest::sole(memory) }
}

#[test]
fn a_window_target_is_checked_in_order() {
    let (mut world, mut memory) = world(Place::Context);
    put(&mut memory, 0x140, &[7, 8, 4, 0]);
    let args = (ComObject(1), Va::new(0x100), Va::new(0x140), Va::new(0x180));
    let Ok(Step::Ask(Wanted::Exists(7), next)) = CreateHwndRenderTarget::start(hosted(&mut world, &mut memory), args) else { panic!("ウィンドウを確かめる") };
    let gone = CreateHwndRenderTarget::resume(hosted(&mut world, &mut memory), next, 0);
    assert_eq!(gone, done(INVALID_WINDOW));
    let Ok(Step::Ask(Wanted::Make(plan), next)) = CreateHwndRenderTarget::resume(hosted(&mut world, &mut memory), next, 1) else { panic!("描画先を作る") };
    assert_eq!(plan.canvas, Canvas::Window { kind: 0, usage: 0, hwnd: 7, pixels: [8, 4] });
    assert_eq!(CreateHwndRenderTarget::resume(hosted(&mut world, &mut memory), next, 0x2000), done(S_OK));
    assert_eq!(words(&mut memory, 0x180, 1), [0x2000]);
    put(&mut memory, 0x100, &[0, 87, 1]);
    let args = (ComObject(1), Va::new(0x100), Va::new(0x180));
    let Ok(Step::Ask(Wanted::Make(plan), _)) = CreateDcRenderTarget::start(hosted(&mut world, &mut memory), args) else { panic!("描画先を作る") };
    assert_eq!(plan.canvas, Canvas::Dc { kind: 0, usage: 0 });
}

#[test]
fn a_window_target_is_resized() {
    let (mut world, mut memory) = world(Place::Window { kind: 0, hwnd: 7, lost: false, occlusion: Occlusion::Unread, bitmap: 3 });
    put(&mut memory, 0x100, &[8, 4]);
    let args = (ComObject(2), Va::new(0x100));
    let renew = Resize::start(hosted(&mut world, &mut memory), args);
    assert_eq!(renew, Ok(Step::Ask(Wanted::Renew { target: 2, pixels: [8, 4] }, Resumed::Renewed)));
    assert_eq!(Resize::start(hosted(&mut world, &mut memory), args), done(S_OK));
    put(&mut memory, 0x100, &[LARGEST.wrapping_add(1), 4]);
    assert_eq!(Resize::start(hosted(&mut world, &mut memory), args), done(TOO_LARGE));
    assert!(matches!(world.0.place, Place::Window { lost: true, .. }));
    let shown = CheckWindowState::start(hosted(&mut world, &mut memory), (ComObject(2),));
    assert_eq!(shown, Ok(Step::Ask(Wanted::Minimized(7), Resumed::Checked { this: 2 })));
    assert_eq!(CheckWindowState::resume(hosted(&mut world, &mut memory), Resumed::Checked { this: 2 }, 0), done(1));
    assert_eq!(CheckWindowState::resume(hosted(&mut world, &mut memory), Resumed::Checked { this: 2 }, 0), done(0));
}

#[test]
fn a_dc_is_bound() {
    let (mut world, mut memory) = world(Place::Dc { kind: 0, dc: 0, origin: [0, 0], bitmap: 0 });
    put(&mut memory, 0x100, &[9, 1, 1, 5]);
    let rect = Va::new(0x100);
    assert_eq!(BindDc::start(hosted(&mut world, &mut memory), (ComObject(2), Hdc(0), rect)), done(E_INVALIDARG));
    let Ok(Step::Ask(Wanted::IsDc(6), next)) = BindDc::start(hosted(&mut world, &mut memory), (ComObject(2), Hdc(6), rect)) else { panic!("DC を確かめる") };
    let renew = BindDc::resume(hosted(&mut world, &mut memory), next, 1);
    assert_eq!(renew, Ok(Step::Ask(Wanted::Renew { target: 2, pixels: [8, 4] }, Resumed::Renewed)));
    assert!(matches!(world.0.place, Place::Dc { dc: 6, origin: [1, 1], .. }));
}

#[test]
fn a_child_takes_its_parents_shape() {
    let (mut world, mut memory) = world(Place::Context);
    let args = (ComObject(2), Va::new(0), Va::new(0), Va::new(0), Flags(0), Va::new(0x180));
    let Ok(Step::Ask(Wanted::Child(child), next)) = CreateCompatibleRenderTarget::start(hosted(&mut world, &mut memory), args) else { panic!("描画先を作る") };
    assert_eq!((child.pixels, child.dots), ([4, 4], [DPI; 2]));
    assert_eq!(CreateCompatibleRenderTarget::resume(hosted(&mut world, &mut memory), next, 0x2000), done(S_OK));
    let other = (ComObject(2), Va::new(0), Va::new(0), Va::new(0), Flags(2), Va::new(0x180));
    assert_eq!(CreateCompatibleRenderTarget::start(hosted(&mut world, &mut memory), other), done(E_INVALIDARG));
    assert_eq!(words(&mut memory, 0x180, 1), [0]);
}
