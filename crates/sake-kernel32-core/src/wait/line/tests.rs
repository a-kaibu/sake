//! 待つスレッドの列の試験: 並んだ順の一本の並びに、乱数で作った呼び出しの列を同じ順に当てる。

use super::{Lines, Wake};
use proptest::prelude::*;

/// 並べた呼び出し。
#[derive(Clone, Copy, Debug)]
enum Op {
    Join(u32, u8, bool),
    Take(u32, Wake),
    Leave(u32, u8),
    Forget(u8),
}

/// 二つの番地と四つのスレッド (同じものが何度も出るように狭くする)。
fn op() -> impl Strategy<Value = Op> {
    let address = || prop::sample::select(vec![0x1000u32, 0x1004]);
    let wake = prop::sample::select(vec![Wake::One, Wake::All, Wake::Lock]);
    prop_oneof![
        5 => (address(), 0u8..4, any::<bool>()).prop_map(|(at, thread, exclusive)| Op::Join(at, thread, exclusive)),
        3 => (address(), wake).prop_map(|(at, wake)| Op::Take(at, wake)),
        1 => (address(), 0u8..4).prop_map(|(at, thread)| Op::Leave(at, thread)),
        1 => (0u8..4).prop_map(Op::Forget),
    ]
}

/// 模型: (番地, スレッド, 排他) を並んだ順に置く。
type Flat = Vec<(u32, u8, bool)>;

/// `at` の先頭から起こすスレッドを一つずつ外す。
fn taken(flat: &mut Flat, at: u32, wake: Wake) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(place) = flat.iter().position(|row| row.0 == at) {
        let Some(&(_, thread, exclusive)) = flat.get(place) else { break };
        // 錠は、先頭が排他ならそれだけ、共有なら次の排他の前まで。
        if wake == Wake::Lock && exclusive && !out.is_empty() {
            break;
        }
        flat.remove(place);
        out.push(thread);
        if wake == Wake::One || (wake == Wake::Lock && exclusive) {
            break;
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_flat_list(ops in prop::collection::vec(op(), 0..48)) {
        let mut lines = Lines::default();
        let mut flat = Flat::new();
        for op in ops {
            match op {
                Op::Join(at, thread, exclusive) => {
                    lines.join(at, thread, exclusive);
                    flat.push((at, thread, exclusive));
                }
                Op::Take(at, wake) => prop_assert_eq!(lines.take(at, wake), taken(&mut flat, at, wake)),
                Op::Leave(at, thread) => {
                    let before = flat.len();
                    flat.retain(|row| (row.0, row.1) != (at, thread));
                    prop_assert_eq!(lines.leave(at, thread), flat.len() != before);
                }
                Op::Forget(thread) => {
                    lines.forget(thread);
                    flat.retain(|row| row.1 != thread);
                }
            }
            for at in [0x1000, 0x1004] {
                prop_assert_eq!(lines.any_at(at), flat.iter().any(|row| row.0 == at));
            }
        }
    }

    #[test]
    fn only_three_ways_are_named(how in prop_oneof![0u32..5, any::<u32>()]) {
        let expected = [Wake::One, Wake::All, Wake::Lock].into_iter().zip(0u32..).find(|(_, number)| *number == how).map(|(wake, _)| wake);
        prop_assert_eq!(Wake::named(how), expected);
    }
}
