//! 局所ヒープの試験。

mod model;

use super::{Exhausted, Found, Local, Resized, Unknown, Wanted};

fn found(at: u16, size: u16) -> Found {
    Found { at: Some(at), size }
}

fn moved(handle: u16, from: Found, to: Found) -> Result<Result<Resized, Exhausted>, Unknown> {
    Ok(Ok(Resized { handle, from, to }))
}

/// 動かせる塊 (ハンドル 2、中身 4) と、固定の塊 8 と 12 が、4 バイトずつ並ぶヒープ。
fn three() -> Local {
    let mut heap = Local::new(0..0x40);
    assert_eq!((heap.movable(4), heap.fixed(4), heap.fixed(4)), (Ok(2), Ok(8), Ok(12)));
    heap
}

/// 大きさと移してよいかを並べて書く [`Local::resize`]。
trait Ask {
    fn ask(&mut self, handle: u16, size: u16, moveable: bool) -> Result<Result<Resized, Exhausted>, Unknown>;
}

impl Ask for Local {
    fn ask(&mut self, handle: u16, size: u16, moveable: bool) -> Result<Result<Resized, Exhausted>, Unknown> {
        self.resize(handle, Wanted { size, moveable })
    }
}

#[test]
fn pieces_never_meet() {
    // 決まった手順の擬似乱数で取り返しを繰り返し、生きている塊どうしが重ならないことを全て見る。
    let (first, end) = (0x101_u16, 0x400_u16);
    let mut heap = Local::new(first..end);
    let mut live: Vec<u16> = Vec::new();
    let mut seed = 1_u32;
    for _ in 0..4000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let [_, size, pick, kind] = seed.to_le_bytes();
        let size = u16::from(size);
        match kind % 4 {
            0 => live.extend(heap.fixed(size)),
            1 => live.extend(heap.movable(size)),
            2 if !live.is_empty() => assert_eq!(heap.free(live.swap_remove(usize::from(pick) % live.len())), Ok(())),
            3 if !live.is_empty() => {
                let index = usize::from(pick) % live.len();
                if let Ok(Ok(resized)) = heap.ask(live[index], size, pick % 2 == 0) {
                    assert_eq!(heap.find(resized.handle), Ok(resized.to));
                    live[index] = resized.handle;
                }
            }
            _ => {}
        }
        let mut ranges: Vec<(u32, u32)> = live.iter().filter(|handle| **handle % 4 == 2).map(|handle| (u32::from(*handle) - 2, u32::from(*handle) + 2)).collect();
        for handle in &live {
            let Ok(Found { at, size }) = heap.find(*handle) else { panic!("{handle:#x} は生きている") };
            ranges.extend(at.map(|at| (u32::from(at), u32::from(at) + u32::from(size.max(1)))));
        }
        ranges.sort_unstable();
        assert!(ranges.iter().all(|(start, stop)| start % 4 == 0 && *start >= u32::from(first) && *stop <= u32::from(end)));
        assert!(ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0), "{ranges:x?}");
        assert_eq!(ranges.len(), heap.pieces.len());
    }
    assert!(live.len() > 3);
}

#[test]
fn handles_and_addresses_are_told_apart() {
    let mut heap = Local::new(0x10..0x40);
    assert_eq!((heap.fixed(5), heap.movable(6), heap.fixed(0)), (Ok(0x10), Ok(0x1A), Ok(0x24)));
    assert_eq!((heap.find(0x10), heap.find(0x1A), heap.find(0x24)), (Ok(found(0x10, 5)), Ok(found(0x1C, 6)), Ok(found(0x24, 0))));
    // 欄の頭と、動かせる塊の中身の位置と、塊の途中は、ハンドルではない。
    for wrong in [0x18, 0x1C, 0x12, 0] {
        assert_eq!((heap.find(wrong), heap.free(wrong)), (Err(Unknown), Err(Unknown)));
        assert_eq!(heap.ask(wrong, 1, true), Err(Unknown));
    }
    assert_eq!((heap.free(0x1A), heap.free(0x1A)), (Ok(()), Err(Unknown)));
    assert_eq!((heap.fixed(12), heap.free(0x18)), (Ok(0x18), Ok(())));
    assert_eq!((heap.free(0x10), heap.free(0x24), heap.pieces.len()), (Ok(()), Ok(()), 0));
}

#[test]
fn a_full_heap_refuses() {
    let mut heap = Local::new(0x10..0x20);
    let empty = heap.clone();
    // 欄は入るが中身が入らない。
    assert_eq!((heap.movable(13), &heap), (Err(Exhausted), &empty));
    assert_eq!((heap.fixed(17), &heap), (Err(Exhausted), &empty));
    assert_eq!((heap.movable(12), heap.fixed(0), heap.movable(0)), (Ok(0x12), Err(Exhausted), Err(Exhausted)));
    let mut top = Local::new(0xFFFC..0xFFFF);
    assert_eq!((top.fixed(1), top.movable(0)), (Err(Exhausted), Err(Exhausted)));
}

#[test]
fn pieces_grow_in_place_when_they_can() {
    let mut heap = three();
    assert_eq!(heap.free(8), Ok(()));
    assert_eq!(heap.ask(2, 8, false), moved(2, found(4, 4), found(4, 8)));
    // 次の塊に当たると、ハンドルはそのままで中身が移る。
    assert_eq!(heap.ask(2, 9, false), moved(2, found(4, 8), found(16, 9)));
    // 最後の塊は終わりまで伸び、移る先を探すときは自分の場所も空きと見る。
    assert_eq!(heap.ask(2, 0x30, false), moved(2, found(16, 9), found(16, 0x30)));
    assert_eq!(heap.free(12), Ok(()));
    assert_eq!(heap.ask(2, 0x3C, false), moved(2, found(16, 0x30), found(4, 0x3C)));
    assert_eq!(heap.ask(2, 0x3D, true), Ok(Err(Exhausted)));
}

#[test]
fn locked_and_fixed_pieces_stay() {
    let mut heap = three();
    assert_eq!(heap.lock(2), Ok(found(4, 4)));
    let before = heap.clone();
    assert_eq!((heap.ask(2, 5, false), heap.ask(8, 5, false), &heap), (Ok(Err(Exhausted)), Ok(Err(Exhausted)), &before));
    // LMEM_MOVEABLE を付ければどちらも動く。固定の塊はハンドルも変わる。
    assert_eq!(heap.ask(2, 5, true), moved(2, found(4, 4), found(16, 5)));
    assert_eq!(heap.ask(8, 9, true), moved(24, found(8, 4), found(24, 9)));
    assert_eq!((heap.find(8), heap.find(24)), (Err(Unknown), Ok(found(24, 9))));
    // 錠の掛かった塊と固定の塊は、0 バイトにしても捨てない。
    assert_eq!(heap.ask(2, 0, true), moved(2, found(16, 5), found(16, 0)));
    assert_eq!(heap.ask(24, 0, true), moved(24, found(24, 9), found(24, 0)));
}

#[test]
fn discarding_keeps_the_handle() {
    let mut heap = Local::new(0..0x20);
    let gone = Found { at: None, size: 0 };
    assert_eq!((heap.movable(4), heap.movable(0)), (Ok(2), Ok(10)));
    assert_eq!(heap.ask(2, 0, false), moved(2, found(4, 4), found(4, 0)));
    assert_eq!(heap.ask(2, 0, true), moved(2, found(4, 0), gone));
    assert_eq!((heap.find(2), heap.find(10), heap.lock(2), heap.unlock(2)), (Ok(gone), Ok(gone), Ok(gone), Ok(0)));
    assert_eq!(heap.ask(2, 4, false), moved(2, gone, found(4, 4)));
    assert_eq!((heap.free(10), heap.free(2), heap.pieces.len(), heap.handles.len()), (Ok(()), Ok(()), 0, 0));
}

#[test]
fn locks_are_counted() {
    let mut heap = Local::new(0..0x20);
    assert_eq!((heap.movable(4), heap.fixed(4)), (Ok(2), Ok(8)));
    assert_eq!((heap.lock(2), heap.lock(2), heap.unlock(2), heap.unlock(2), heap.unlock(2)), (Ok(found(4, 4)), Ok(found(4, 4)), Ok(1), Ok(0), Ok(0)));
    assert_eq!((heap.lock(8), heap.unlock(8), heap.lock(4), heap.unlock(4)), (Ok(found(8, 4)), Ok(0), Err(Unknown), Err(Unknown)));
    assert!((0..300).all(|_| heap.lock(2).is_ok()));
    assert_eq!(heap.unlock(2), Ok(254));
}
