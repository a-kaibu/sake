use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::WindowWords;

/// 表への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Op {
    Reserve(u8, u8),
    UserData(u8, u64),
    IdHigh(u8, u32),
    Byte(u8, u8, u8),
    Forget(u8),
}

fn op() -> impl Strategy<Value = Op> {
    let hwnd = 0..4_u8;
    prop_oneof![
        (hwnd.clone(), 0..5_u8).prop_map(|(hwnd, length)| Op::Reserve(hwnd, length)),
        (hwnd.clone(), any::<u64>()).prop_map(|(hwnd, value)| Op::UserData(hwnd, value)),
        (hwnd.clone(), any::<u32>()).prop_map(|(hwnd, value)| Op::IdHigh(hwnd, value)),
        (hwnd.clone(), 0..5_u8, any::<u8>()).prop_map(|(hwnd, at, byte)| Op::Byte(hwnd, at, byte)),
        hwnd.prop_map(Op::Forget),
    ]
}

/// 模型の一つのウィンドウ: 利用者の値、番号の上の語、追加のバイト。
type Window = (u64, u32, Vec<u8>);

proptest! {
    /// 表は、ウィンドウごとの記録をそのまま持つ模型と同じに振る舞う。
    #[test]
    fn the_words_follow_the_window_records(ops in prop::collection::vec(op(), 0..60)) {
        let mut table = WindowWords::default();
        let mut model: [Window; 4] = Default::default();
        for op in ops {
            match op {
                Op::Reserve(hwnd, length) => {
                    table.reserve(Hwnd(u32::from(hwnd)), usize::from(length));
                    if length != 0 {
                        model[usize::from(hwnd)].2 = vec![0; usize::from(length)];
                    }
                }
                Op::UserData(hwnd, value) => {
                    let old = core::mem::replace(&mut model[usize::from(hwnd)].0, value);
                    prop_assert_eq!(table.set_user_data(Hwnd(u32::from(hwnd)), value), old);
                }
                Op::IdHigh(hwnd, value) => {
                    table.set_id_high(Hwnd(u32::from(hwnd)), value);
                    model[usize::from(hwnd)].1 = value;
                }
                Op::Byte(hwnd, at, byte) => {
                    if let Some(slot) = table.extra_mut(Hwnd(u32::from(hwnd))).get_mut(usize::from(at)) {
                        *slot = byte;
                    }
                    if let Some(slot) = model[usize::from(hwnd)].2.get_mut(usize::from(at)) {
                        *slot = byte;
                    }
                }
                Op::Forget(hwnd) => {
                    table.forget(Hwnd(u32::from(hwnd)));
                    model[usize::from(hwnd)] = Window::default();
                }
            }
            for (hwnd, (user_data, id_high, extra)) in (0..4_u32).zip(&model) {
                prop_assert_eq!(table.user_data(Hwnd(hwnd)), *user_data);
                prop_assert_eq!(table.id_high(Hwnd(hwnd)), *id_high);
                prop_assert_eq!(table.extra(Hwnd(hwnd)), &extra[..]);
            }
        }
    }
}
