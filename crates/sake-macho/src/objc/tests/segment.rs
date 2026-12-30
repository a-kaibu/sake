//! 組んでいるセグメントと、それを一つの Mach-O のファイルにすること。

use sake_ordered::BTreeMap;

use crate::linking::tests::{Chained, command, put, segment};

pub(super) const BASE: u64 = 0x1_0000_0000;
pub(super) const PAGE: usize = 0x1000;
/// 表を置くセグメントの、ファイルの中の位置 (番地は `BASE` にこれを足したもの)。
pub(super) const DATA: usize = 0x2000;
/// 取り込む名前。
pub(super) const IMPORTS: [&str; 2] = ["_OBJC_CLASS_$_NSObject", "___CFConstantStringClassReference"];

pub(super) fn address(at: usize) -> u64 {
    BASE.saturating_add(u64::try_from(DATA.saturating_add(at)).unwrap())
}

pub(super) fn small(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

/// 番地の欄の中身。
#[derive(Clone, Copy)]
pub(super) enum Slot {
    /// セグメントの中の位置を指す。
    To(usize),
    Import(usize),
}

/// 組んでいるセグメント。
#[derive(Default)]
pub(super) struct Segment {
    pub(super) bytes: Vec<u8>,
    pub(super) slots: BTreeMap<usize, Slot>,
    sections: Vec<(&'static str, usize, usize)>,
}

impl Segment {
    /// 0 の `size` バイトを 8 の境に取る。
    pub(super) fn take(&mut self, size: usize) -> usize {
        let at = self.bytes.len().next_multiple_of(8);
        self.bytes.resize(at.saturating_add(size), 0);
        at
    }

    pub(super) fn text(&mut self, text: &str) -> usize {
        let at = self.take(text.len().saturating_add(1));
        put(&mut self.bytes, at, text.as_bytes());
        at
    }

    pub(super) fn word(&mut self, at: usize, value: u32) {
        put(&mut self.bytes, at, &value.to_le_bytes());
    }

    pub(super) fn long(&mut self, at: usize, value: u64) {
        put(&mut self.bytes, at, &value.to_le_bytes());
    }

    pub(super) fn point(&mut self, at: usize, to: usize) {
        self.slots.insert(at, Slot::To(to));
    }

    /// `at` の欄に、`to` までの符号付きの距離を書く。
    pub(super) fn relative(&mut self, at: usize, to: usize) {
        let distance = i32::try_from(to).unwrap().checked_sub(i32::try_from(at).unwrap()).unwrap();
        self.word(at, distance.cast_unsigned());
    }

    /// `name` のセクションに `size` バイトを取る。
    pub(super) fn section(&mut self, name: &'static str, size: usize) -> usize {
        let at = self.take(size);
        self.sections.push((name, at, size));
        at
    }

    /// ファイルにする。
    pub(super) fn file(mut self) -> Vec<u8> {
        let size = self.bytes.len().next_multiple_of(PAGE).max(PAGE);
        self.bytes.resize(size, 0);
        let pages = size / PAGE;
        // 鎖: ページごとに、欄を前から繋ぐ
        let mut firsts = vec![0xFFFF_u16; pages];
        let slots: Vec<(usize, Slot)> = self.slots.iter().map(|(at, slot)| (*at, *slot)).collect();
        for (index, (at, slot)) in slots.iter().enumerate() {
            let next = slots.get(index.saturating_add(1)).filter(|(later, _)| later / PAGE == at / PAGE).map_or(0, |(later, _)| later.saturating_sub(*at) / 4);
            let raw = match slot {
                Slot::To(to) => u64::try_from(DATA.saturating_add(*to)).unwrap(),
                Slot::Import(import) => 1 << 63 | u64::try_from(*import).unwrap(),
            };
            self.long(*at, raw | u64::try_from(next).unwrap() << 51);
            let first = firsts.get_mut(at / PAGE).unwrap();
            if *first == 0xFFFF {
                *first = u16::try_from(at % PAGE).unwrap();
            }
        }
        let mut names = vec![0];
        let mut entries = Vec::new();
        for name in IMPORTS {
            entries.extend_from_slice(&(1_u32 | small(names.len()) << 9).to_le_bytes());
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        let blob = Chained { format: 1, count: IMPORTS.len(), entries: &entries, names: &names, pointers: 6, firsts: &firsts }.blob();

        let start = u64::try_from(DATA).unwrap();
        let length = u64::try_from(size).unwrap();
        let mut body = segment(address(0), start, length).get(8..).unwrap().to_vec();
        put(&mut body, 56, &small(self.sections.len()).to_le_bytes());
        for (name, at, size) in &self.sections {
            let mut section = vec![0; 80];
            put(&mut section, 0, name.as_bytes());
            put(&mut section, 32, &address(*at).to_le_bytes());
            put(&mut section, 40, &u64::try_from(*size).unwrap().to_le_bytes());
            body.extend_from_slice(&section);
        }
        let mut commands = segment(BASE, 0, start);
        commands.extend(command(0x19, &body));
        let mut library = vec![0; 16];
        put(&mut library, 0, &24_u32.to_le_bytes());
        library.extend_from_slice(b"/usr/lib/libobjc.A.dylib\0");
        commands.extend(command(0xC, &library));
        let place = DATA.saturating_add(size);
        let mut chains = small(place).to_le_bytes().to_vec();
        chains.extend_from_slice(&small(blob.len()).to_le_bytes());
        commands.extend(command(0x8000_0034, &chains));
        let mut out = vec![0; DATA];
        for (at, value) in [0xFEED_FACF, 0x0100_0007, 3, 2, 4, small(commands.len()), 4].into_iter().enumerate() {
            put(&mut out, at.saturating_mul(4), &value.to_le_bytes());
        }
        put(&mut out, 32, &commands);
        out.extend_from_slice(&self.bytes);
        out.extend_from_slice(&blob);
        out
    }
}
