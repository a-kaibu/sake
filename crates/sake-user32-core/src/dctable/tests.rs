use super::{DcKind, Dcs, WindowDc};
use crate::unregister::SharedDcs;
use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_winapi::args::Hwnd;

#[derive(Clone, Copy, Debug)]
enum Op {
    Give(Hgdi, WindowDc),
    Release(Hgdi),
    Forget(Hwnd),
}

fn kinds() -> impl Strategy<Value = DcKind> {
    prop_oneof![Just(DcKind::Get), Just(DcKind::Paint), Just(DcKind::Own), (1_u16..3).prop_map(DcKind::Class)]
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    let dc = (1_u32..5).prop_map(Hgdi);
    let window = (1_u32..4).prop_map(Hwnd);
    let op = prop_oneof![
        (dc.clone(), window.clone(), kinds()).prop_map(|(dc, hwnd, kind)| Op::Give(dc, WindowDc { hwnd, kind })),
        dc.prop_map(Op::Release),
        window.prop_map(Op::Forget),
    ];
    prop::collection::vec(op, 0..40)
}

/// 返していない DC の並びと、最後に返した DC を持つだけの模型。
#[derive(Default)]
struct Model {
    given: Vec<(Hgdi, WindowDc)>,
    released: Option<(Hgdi, Hwnd)>,
}

impl Model {
    fn apply(&mut self, op: Op) {
        match op {
            Op::Give(dc, window) => {
                self.given.retain(|(other, _)| *other != dc);
                self.given.push((dc, window));
            }
            Op::Release(dc) => {
                if let Some((_, window)) = self.given.iter().find(|(other, _)| *other == dc) {
                    self.released = Some((dc, window.hwnd));
                }
                self.given.retain(|(other, _)| *other != dc);
            }
            Op::Forget(hwnd) => {
                self.given.retain(|(_, window)| window.hwnd != hwnd || matches!(window.kind, DcKind::Class(_)));
                if self.released.is_some_and(|(_, released)| released == hwnd) {
                    self.released = None;
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn the_table_agrees_with_a_list(ops in ops()) {
        let mut table = Dcs::default();
        let mut model = Model::default();
        for op in ops {
            match op {
                Op::Give(dc, window) => table.give(dc, window),
                Op::Release(dc) => table.release(dc),
                Op::Forget(hwnd) => table.forget(hwnd),
            }
            model.apply(op);
            for dc in (1..5).map(Hgdi) {
                prop_assert_eq!(table.get(dc), model.given.iter().find(|(other, _)| *other == dc).map(|(_, window)| *window));
                for hwnd in (1..4).map(Hwnd) {
                    prop_assert_eq!(table.released(dc, hwnd), model.released == Some((dc, hwnd)));
                }
            }
            for hwnd in (1..4).map(Hwnd) {
                prop_assert_eq!(table.any_of(hwnd), model.given.iter().any(|(_, window)| window.hwnd == hwnd));
                let own = model.given.iter().filter(|(_, window)| window.kind == DcKind::Own && window.hwnd == hwnd).count();
                prop_assert_eq!(table.kept(DcKind::Own, hwnd).is_some(), own > 0);
            }
            for atom in 1..3 {
                let shared = model.given.iter().any(|(_, window)| window.kind == DcKind::Class(atom));
                prop_assert_eq!(table.shares(atom), shared);
                prop_assert_eq!(table.kept(DcKind::Class(atom), Hwnd(9)).is_some(), shared);
            }
        }
    }

    #[test]
    fn a_class_keeps_one_kind_of_dc(style: u32, atom: u16) {
        let wanted = [(0x20, DcKind::Own), (0x40, DcKind::Class(atom))].into_iter().find(|(bits, _)| style & 0x60 == *bits).map(|(_, kind)| kind);
        prop_assert_eq!(DcKind::kept(style, atom), wanted);
    }
}
