use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{Prop, WindowProps};

/// 表への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Op {
    Set(u32, Prop),
    Remove(u32, u16),
    Mark(u32, u16, Option<u32>),
    Forget(u32),
}

fn op() -> impl Strategy<Value = Op> {
    let (hwnd, atom) = (1..4_u32, 1..5_u16);
    prop_oneof![
        (hwnd.clone(), atom.clone(), any::<u32>(), any::<bool>()).prop_map(|(hwnd, atom, data, named)| Op::Set(hwnd, Prop { atom, data, named })),
        (hwnd.clone(), atom.clone()).prop_map(|(hwnd, atom)| Op::Remove(hwnd, atom)),
        (hwnd.clone(), atom, any::<Option<u32>>()).prop_map(|(hwnd, atom, data)| Op::Mark(hwnd, atom, data)),
        hwnd.prop_map(Op::Forget),
    ]
}

proptest! {
    /// 表は、ウィンドウごとの並びをそのまま持つ模型と同じに振る舞う。
    #[test]
    fn the_props_follow_the_window_lists(ops in prop::collection::vec(op(), 0..60)) {
        let mut table = WindowProps::default();
        let mut model: [Vec<Prop>; 4] = Default::default();
        for op in ops {
            match op {
                Op::Set(hwnd, prop) => {
                    table.set(Hwnd(hwnd), prop);
                    let list = &mut model[hwnd as usize];
                    match list.iter().position(|held| held.atom == prop.atom) {
                        Some(at) => list[at] = Prop { named: list[at].named || prop.named, ..prop },
                        None => list.push(prop),
                    }
                }
                Op::Remove(hwnd, atom) => {
                    let list = &mut model[hwnd as usize];
                    let expected = list.iter().position(|held| held.atom == atom).map(|at| list.swap_remove(at));
                    prop_assert_eq!(table.remove(Hwnd(hwnd), atom), expected);
                }
                Op::Mark(hwnd, atom, data) => {
                    table.mark(Hwnd(hwnd), atom, data);
                    let list = &mut model[hwnd as usize];
                    list.retain(|held| held.atom != atom || held.named);
                    list.extend(data.map(|data| Prop { atom, data, named: false }));
                }
                Op::Forget(hwnd) => {
                    let expected = std::mem::take(&mut model[hwnd as usize]);
                    prop_assert_eq!(table.forget(Hwnd(hwnd)), expected);
                }
            }
            for (hwnd, list) in (0..4_u32).zip(&model) {
                prop_assert_eq!(table.of(Hwnd(hwnd)), &list[..]);
                for atom in 1..5 {
                    prop_assert_eq!(table.find(Hwnd(hwnd), atom), list.iter().find(|held| held.atom == atom).copied());
                }
            }
        }
    }
}
