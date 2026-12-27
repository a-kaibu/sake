//! 大域ヒープを、ハンドルごとの塊を並べただけの模型と比べる。

use proptest::prelude::*;

use super::*;
use crate::system::tests::system;

/// ヒープへの操作。塊は、生きている並びの中の位置で選ぶ。
#[derive(Clone, Copy, Debug)]
enum Step {
    Place(Room, bool),
    Remove(prop::sample::Index),
    Move(prop::sample::Index, Room),
    Lock(prop::sample::Index),
    Unlock(prop::sample::Index),
}

fn room() -> impl Strategy<Value = Room> {
    (0x1_0000_u32..0x7000_0000, 1_u32..0x3_0000).prop_map(|(base, size)| Room { base: Va::new(base), size: NonZeroU32::new(size).unwrap() })
}

fn step() -> impl Strategy<Value = Step> {
    let at = any::<prop::sample::Index>;
    prop_oneof![
        3 => (room(), any::<bool>()).prop_map(|(room, movable)| Step::Place(room, movable)),
        1 => at().prop_map(Step::Remove),
        1 => (at(), room()).prop_map(|(at, room)| Step::Move(at, room)),
        2 => at().prop_map(Step::Lock),
        2 => at().prop_map(Step::Unlock),
    ]
}

/// 模型の塊: ハンドルと中身。
type Live = Vec<(u32, Piece)>;

fn chosen(live: &Live, index: prop::sample::Index) -> Option<usize> {
    (!live.is_empty()).then(|| index.index(live.len()))
}

proptest! {
    /// どの順に取り、移し、返し、錠を掛けても、模型と同じ塊が見え、錠の答えは塊の頭を指す。
    #[test]
    fn blocks_follow_their_model(steps in prop::collection::vec(step(), 1..40)) {
        let mut system = system();
        let mut live: Live = Vec::new();
        for step in steps {
            match step {
                Step::Place(room, movable) => {
                    let handle = u32::from(system.global_place(room, movable).unwrap().unwrap());
                    prop_assert!(live.iter().all(|(other, _)| *other != handle));
                    prop_assert_eq!(handle & 1 == 0, movable);
                    live.push((handle, Piece { base: room.base, size: room.size.get(), movable, locks: 0 }));
                }
                Step::Remove(index) => {
                    let Some(at) = chosen(&live, index) else { continue };
                    let (handle, piece) = live.swap_remove(at);
                    prop_assert_eq!(system.global_remove(handle), Ok(Some(piece.base)));
                    prop_assert_eq!(system.global_remove(handle), Ok(None));
                    prop_assert_eq!(system.global.lock(handle), None);
                    prop_assert_eq!(system.global.unlock(handle), None);
                }
                Step::Move(index, room) => {
                    let Some(at) = chosen(&live, index) else { continue };
                    let (handle, piece) = &mut live[at];
                    match system.global_move(*handle, room).unwrap() {
                        Moved::From(old) => {
                            prop_assert_eq!(old, piece.base);
                            (piece.base, piece.size) = (room.base, room.size.get());
                        }
                        // 断るのは、続きのセレクターが要る大きさにするときだけ。
                        Moved::Refused => prop_assert!(room.size.get().div_ceil(0x1_0000) > piece.size.div_ceil(0x1_0000)),
                    }
                }
                Step::Lock(index) => {
                    let Some(at) = chosen(&live, index) else { continue };
                    let (handle, piece) = &mut live[at];
                    let far = system.global.lock(*handle).unwrap();
                    prop_assert_eq!(system.linear(far), Some(piece.base));
                    if piece.movable {
                        piece.locks = piece.locks.saturating_add(1);
                    }
                }
                Step::Unlock(index) => {
                    let Some(at) = chosen(&live, index) else { continue };
                    let (handle, piece) = &mut live[at];
                    piece.locks = piece.locks.saturating_sub(1);
                    prop_assert_eq!(system.global.unlock(*handle), Some(piece.locks));
                }
            }
            for (handle, piece) in &live {
                prop_assert_eq!(system.global.get(*handle), Some(*piece));
            }
        }
        // 番地に収まらない領域は、表を変えずに断る。
        let torn = Room { base: Va::new(u32::MAX), size: NonZeroU32::new(2).unwrap() };
        prop_assert_eq!(system.global_place(torn, false), Err(Torn));
        prop_assert_eq!(system.global_move(0, torn), Err(Torn));
    }

    /// セレクターが尽きたら、新しい塊を断り、大きくする移動も断って前の塊を残す。
    #[test]
    fn a_full_table_keeps_what_it_has(size in 0x10_0000_u32..0x200_0000) {
        let mut system = system();
        let room = Room { base: Va::new(0x10_0000), size: NonZeroU32::new(size).unwrap() };
        let mut handles = Vec::new();
        while let Some(handle) = system.global_place(room, true).unwrap() {
            handles.push(u32::from(handle));
        }
        let first = handles[0];
        let all = Room { base: Va::new(0x1000), size: NonZeroU32::new(0x7000_0000).unwrap() };
        prop_assert_eq!(system.global_move(first, all), Ok(Moved::Refused));
        prop_assert_eq!(system.global.get(first).unwrap().base, room.base);
    }
}
