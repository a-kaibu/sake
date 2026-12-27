//! 局所ヒープの塊の大きさを変えた後に書くことを、本物の割り付けと、位置から位置へ写すだけの模型とで比べる。

use proptest::prelude::*;
use sake_win16::heap::{Local, Wanted};

use super::*;

/// 自動データの中身。
struct Data(Vec<u8>);

impl Data {
    fn new() -> Data {
        Data(vec![0xEE; 0x1_0000])
    }

    fn read(&self, at: u16, len: u16) -> Vec<u8> {
        self.0.iter().skip(usize::from(at)).take(usize::from(len)).copied().collect()
    }

    fn write(&mut self, at: u16, bytes: &[u8]) {
        for (to, from) in self.0.iter_mut().skip(usize::from(at)).zip(bytes) {
            *to = *from;
        }
    }

    /// 書くことを順に行う。
    fn settle(&mut self, settled: Settled) {
        if let Some((old, new)) = settled.copy {
            let bytes = self.read(old.at, old.len);
            self.write(new, &bytes);
        }
        if let Some((field, at)) = settled.entry {
            self.write(field, &at.to_le_bytes());
        }
        if let Some(cleared) = settled.cleared {
            self.write(cleared.at, &vec![0; usize::from(cleared.len)]);
        }
    }
}

proptest! {
    /// どの順に大きさを変えても、塊は両方の大きさに収まる中身を保ち、延びた所は 0 で、動かせる塊のハンドルは今の位置を指す。
    #[test]
    fn a_resized_piece_keeps_what_fits(movable: bool, first in 1_u16..200, filler in prop::option::of(1_u16..100), sizes in prop::collection::vec((0_u16..400, any::<bool>(), any::<u8>()), 1..8)) {
        let mut heap = Local::new(0x100..0xFFF0);
        let mut data = Data::new();
        let mut handle = if movable { heap.movable(first) } else { heap.fixed(first) }.unwrap();
        // 後ろの塊があると、延ばすときに動く。
        if let Some(size) = filler {
            heap.fixed(size).unwrap();
        }
        let at = heap.find(handle).unwrap().at.unwrap();
        let mut held = vec![0x55; usize::from(first)];
        data.write(at, &held);
        for (size, clear, mark) in sizes {
            let resized = heap.resize(handle, Wanted { size, moveable: true }).unwrap().unwrap();
            data.settle(Settled::of(resized, clear));
            handle = resized.handle;
            let known = held.len().min(usize::from(size));
            held.truncate(known);
            let Some(at) = resized.to.at else {
                prop_assert_eq!(data.read(handle, 2), vec![0, 0]);
                held.clear();
                continue;
            };
            let now = data.read(at, size);
            prop_assert_eq!(&now[..known], &held[..]);
            if clear {
                prop_assert!(now[known..].iter().all(|byte| *byte == 0));
            }
            if movable {
                prop_assert_eq!(data.read(handle, 2), at.to_le_bytes().to_vec());
            }
            held = vec![mark; usize::from(size)];
            data.write(at, &held);
        }
    }
}
