//! JPEG の算術符号。

use super::source::Source;
use super::{Block, Conditions, Pass, put};

/// 確率の状態ごとの、少ない側の幅と、多い側・少ない側の後の状態 (最上位のビットは多い側の入れ替え)。
const STATES: [(u32, u8, u8); 114] = [
    (0x5a1d, 1, 129), (0x2586, 2, 14), (0x1114, 3, 16), (0x080b, 4, 18), (0x03d8, 5, 20), (0x01da, 6, 23), (0x00e5, 7, 25), (0x006f, 8, 28),
    (0x0036, 9, 30), (0x001a, 10, 33), (0x000d, 11, 35), (0x0006, 12, 9), (0x0003, 13, 10), (0x0001, 13, 12), (0x5a7f, 15, 143),
    (0x3f25, 16, 36), (0x2cf2, 17, 38), (0x207c, 18, 39), (0x17b9, 19, 40), (0x1182, 20, 42), (0x0cef, 21, 43), (0x09a1, 22, 45),
    (0x072f, 23, 46), (0x055c, 24, 48), (0x0406, 25, 49), (0x0303, 26, 51), (0x0240, 27, 52), (0x01b1, 28, 54), (0x0144, 29, 56),
    (0x00f5, 30, 57), (0x00b7, 31, 59), (0x008a, 32, 60), (0x0068, 33, 62), (0x004e, 34, 63), (0x003b, 35, 32), (0x002c, 9, 33),
    (0x5ae1, 37, 165), (0x484c, 38, 64), (0x3a0d, 39, 65), (0x2ef1, 40, 67), (0x261f, 41, 68), (0x1f33, 42, 69), (0x19a8, 43, 70),
    (0x1518, 44, 72), (0x1177, 45, 73), (0x0e74, 46, 74), (0x0bfb, 47, 75), (0x09f8, 48, 77), (0x0861, 49, 78), (0x0706, 50, 79),
    (0x05cd, 51, 48), (0x04de, 52, 50), (0x040f, 53, 50), (0x0363, 54, 51), (0x02d4, 55, 52), (0x025c, 56, 53), (0x01f8, 57, 54),
    (0x01a4, 58, 55), (0x0160, 59, 56), (0x0125, 60, 57), (0x00f6, 61, 58), (0x00cb, 62, 59), (0x00ab, 63, 61), (0x008f, 32, 61),
    (0x5b12, 65, 193), (0x4d04, 66, 80), (0x412c, 67, 81), (0x37d8, 68, 82), (0x2fe8, 69, 83), (0x293c, 70, 84), (0x2379, 71, 86),
    (0x1edf, 72, 87), (0x1aa9, 73, 87), (0x174e, 74, 72), (0x1424, 75, 72), (0x119c, 76, 74), (0x0f6b, 77, 74), (0x0d51, 78, 75),
    (0x0bb6, 79, 77), (0x0a40, 48, 77), (0x5832, 81, 208), (0x4d1c, 82, 88), (0x438e, 83, 89), (0x3bdd, 84, 90), (0x34ee, 85, 91),
    (0x2eae, 86, 92), (0x299a, 87, 93), (0x2516, 71, 86), (0x5570, 89, 216), (0x4ca9, 90, 95), (0x44d9, 91, 96), (0x3e22, 92, 97),
    (0x3824, 93, 99), (0x32b4, 94, 99), (0x2e17, 86, 93), (0x56a8, 96, 223), (0x4f46, 97, 101), (0x47e5, 98, 102), (0x41cf, 99, 103),
    (0x3c3d, 100, 104), (0x375e, 93, 99), (0x5231, 102, 105), (0x4c0f, 103, 106), (0x4639, 104, 107), (0x415e, 99, 103), (0x5627, 106, 233),
    (0x50e7, 107, 108), (0x4b85, 103, 109), (0x5597, 109, 110), (0x504f, 107, 111), (0x5a10, 111, 238), (0x5522, 109, 112),
    (0x59eb, 111, 240), (0x5a1d, 113, 113),
];
/// 等しい確率のままの状態。
const EVEN: u8 = 113;
/// 直流の大きさの状態の始まり。
const LARGE: usize = 20;

/// 算術符号の走査の読み手。
#[derive(Clone, Debug)]
pub(super) struct Arithmetic {
    conditions: Conditions,
    /// 走査の部品ごとの、直流と交流の表の番目。
    tables: Vec<(u8, u8)>,
    /// 走査の部品ごとの、前の直流と、次の直流の状態の始まり。
    last: Vec<(i32, usize)>,
    /// 直流と交流の表ごとの状態。
    dc: Vec<[u8; 64]>,
    ac: Vec<[u8; 256]>,
    even: u8,
    code: i64,
    width: i64,
    /// 次のバイトまでのビット数。
    shift: i32,
    /// 区切りの中の符号が壊れた。
    broken: bool,
}

impl Arithmetic {
    /// 走査の部品ごとの表の番目から作る。
    ///
    /// # 契約
    /// - 後: 状態が全て 0 の、走査の初めの読み手 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 番目は 4 ビットの値
    #[flux_rs::spec(fn(Conditions, Vec<(u8, u8)>) -> Self)]
    pub(super) fn new(conditions: Conditions, tables: Vec<(u8, u8)>) -> Arithmetic {
        Arithmetic {
            conditions,
            last: vec![(0, 0); tables.len()],
            tables,
            dc: vec![[0; 64]; 16],
            ac: vec![[0; 256]; 16],
            even: EVEN,
            code: 0,
            width: 0,
            shift: -16,
            broken: false,
        }
    }

    /// 区切りの後の初めの状態に戻す。
    ///
    /// # 契約
    /// - 後: 段が使う状態と前の直流は 0 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 段はどれでも
    #[flux_rs::spec(fn(&mut Self, Pass))]
    pub(super) fn restart(&mut self, pass: Pass) {
        let (dc, ac) = match pass {
            Pass::Whole => (true, true),
            Pass::First { start, .. } => (start == 0, start != 0),
            Pass::More { start, .. } => (false, start != 0),
        };
        for &(dc_table, ac_table) in &self.tables {
            if dc && let Some(states) = self.dc.get_mut(usize::from(dc_table)) {
                states.fill(0);
            }
            if ac && let Some(states) = self.ac.get_mut(usize::from(ac_table)) {
                states.fill(0);
            }
        }
        if dc {
            self.last.fill((0, 0));
        }
        self.code = 0;
        self.width = 0;
        self.shift = -16;
        self.broken = false;
    }

    /// 状態 `state` で次の一つを読む。
    ///
    /// # 契約
    /// - 後: 読んだビット。状態は次の状態になる @test(jpegs_match_the_reference)
    /// - 変える: self, source, state
    ///
    /// 篩型で絞らない: 状態は表の番目
    #[flux_rs::spec(fn(&mut Self, &mut Source, &mut u8) -> bool)]
    fn decide(&mut self, source: &mut Source<'_>, state: &mut u8) -> bool {
        while self.width < 0x8000 {
            self.shift = self.shift.wrapping_sub(1);
            if self.shift < 0 {
                let byte = source.coded().unwrap_or(0);
                self.code = self.code.wrapping_shl(8) | i64::from(byte);
                self.shift = self.shift.wrapping_add(8);
                if self.shift < 0 {
                    self.shift = self.shift.wrapping_add(1);
                    if self.shift == 0 {
                        self.width = 0x8000;
                    }
                }
            }
            self.width = self.width.wrapping_shl(1);
        }
        let old = *state;
        let (small, likely, unlikely) = STATES.get(usize::from(old & 0x7f)).copied().unwrap_or((0, 0, 0));
        let small = i64::from(small);
        self.width = self.width.wrapping_sub(small);
        let edge = self.width.wrapping_shl(self.shift.unsigned_abs());
        let common = old >> 7 == 1;
        let kept = |next: u8| (old & 0x80) ^ next;
        if self.code >= edge {
            self.code = self.code.wrapping_sub(edge);
            let narrow = self.width < small;
            self.width = small;
            *state = kept(if narrow { likely } else { unlikely });
            common == narrow
        } else if self.width < 0x8000 {
            let narrow = self.width < small;
            *state = kept(if narrow { unlikely } else { likely });
            common != narrow
        } else {
            common
        }
    }

    /// 直流の状態で読む。
    ///
    /// # 契約
    /// - 後: 読んだビット。表の外なら偽 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, usize) -> bool)]
    fn dc(&mut self, source: &mut Source<'_>, table: usize, at: usize) -> bool {
        let Some(mut state) = self.dc.get(table).and_then(|states| states.get(at)).copied() else { return false };
        let bit = self.decide(source, &mut state);
        if let Some(slot) = self.dc.get_mut(table).and_then(|states| states.get_mut(at)) {
            *slot = state;
        }
        bit
    }

    /// 交流の状態で読む。
    ///
    /// # 契約
    /// - 後: 読んだビット。表の外なら偽 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, usize) -> bool)]
    fn ac(&mut self, source: &mut Source<'_>, table: usize, at: usize) -> bool {
        let Some(mut state) = self.ac.get(table).and_then(|states| states.get(at)).copied() else { return false };
        let bit = self.decide(source, &mut state);
        if let Some(slot) = self.ac.get_mut(table).and_then(|states| states.get_mut(at)) {
            *slot = state;
        }
        bit
    }

    /// 等しい確率で読む。
    ///
    /// # 契約
    /// - 後: 読んだビット @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 引数の値に寄らない
    #[flux_rs::spec(fn(&mut Self, &mut Source) -> bool)]
    fn even(&mut self, source: &mut Source<'_>) -> bool {
        let mut state = self.even;
        let bit = self.decide(source, &mut state);
        self.even = state;
        bit
    }

    /// 次の直流の値。
    ///
    /// # 契約
    /// - 拒む: 大きすぎる差は `None` で、区切りの終わりまで壊れたとみなす @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品の前の値に、読んだ差を足した値 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 部品はどの番目でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize) -> Option<i32>)]
    fn level(&mut self, source: &mut Source<'_>, part: usize) -> Option<i32> {
        let table = usize::from(self.tables.get(part)?.0);
        let (last, start) = *self.last.get(part)?;
        if !self.dc(source, table, start) {
            self.last.get_mut(part)?.1 = 0;
            return Some(last);
        }
        let negative = self.dc(source, table, start.wrapping_add(1));
        let mut at = start.wrapping_add(if negative { 3 } else { 2 });
        let mut size = 0_i32;
        if self.dc(source, table, at) {
            size = 1;
            at = LARGE;
            while self.dc(source, table, at) {
                size = size.wrapping_shl(1);
                if size == 0x8000 {
                    self.broken = true;
                    return None;
                }
                at = at.wrapping_add(1);
            }
        }
        let bounds = self.conditions.dc.get(table).copied().unwrap_or((0, 1));
        let half = |bound: u8| 1_i32.wrapping_shl(u32::from(bound)) >> 1;
        let side = if negative { 4_usize } else { 0 };
        let next = if size < half(bounds.0) {
            0
        } else if size > half(bounds.1) {
            side.wrapping_add(12)
        } else {
            side.wrapping_add(4)
        };
        let mut value = size;
        while size > 1 {
            size >>= 1;
            if self.dc(source, table, at.wrapping_add(14)) {
                value |= size;
            }
        }
        value = value.wrapping_add(1);
        let level = if negative { last.wrapping_sub(value) } else { last.wrapping_add(value) } & 0xffff;
        *self.last.get_mut(part)? = (level, next);
        Some(level)
    }

    /// 一つの区画を読む。
    ///
    /// # 契約
    /// - 拒む: 壊れた符号は偽。区切りの終わりまで、残りの区画は読まない @test(broken_jpegs_answer_as_windows)
    /// - 後: 段 `pass` の係数が区画に入る @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 段の範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, Pass, &mut Block) -> bool)]
    pub(super) fn block(&mut self, source: &mut Source<'_>, part: usize, pass: Pass, block: &mut Block) -> bool {
        if let Pass::More { start: 0, low, .. } = pass {
            if self.even(source) && let Some(level) = block.first_mut() {
                *level |= 1_i16.wrapping_shl(low);
            }
            return true;
        }
        if self.broken {
            return false;
        }
        match pass {
            Pass::Whole => {
                let Some(level) = self.level(source, part) else { return false };
                put(block, 0, level);
                self.band(source, part, (1, 63, 0), block);
            }
            Pass::First { start: 0, low, .. } => {
                let Some(level) = self.level(source, part) else { return false };
                put(block, 0, level.wrapping_shl(low));
            }
            Pass::First { start, end, low } => self.band(source, part, (start, end, low), block),
            Pass::More { start, end, low } => self.refine(source, part, (start, end, low), block),
        }
        !self.broken
    }

    /// `start` から `end` までの交流の係数を読む。
    ///
    /// # 契約
    /// - 後: 終わりを越える 0 の続きと大きすぎる値は、壊れたとみなす @test(broken_jpegs_answer_as_windows)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, (usize, usize, u32), &mut Block))]
    fn band(&mut self, source: &mut Source<'_>, part: usize, (start, end, low): (usize, usize, u32), block: &mut Block) {
        let table = self.tables.get(part).map_or(0, |&(_, table)| usize::from(table));
        let split = usize::from(self.conditions.ac.get(table).copied().unwrap_or(5));
        let mut at = start;
        while at <= end {
            let states = |at: usize| at.wrapping_sub(1).wrapping_mul(3);
            if self.ac(source, table, states(at)) {
                return;
            }
            while !self.ac(source, table, states(at).wrapping_add(1)) {
                at = at.wrapping_add(1);
                if at > end {
                    self.broken = true;
                    return;
                }
            }
            let negative = self.even(source);
            let mut state = states(at).wrapping_add(2);
            let mut size = 0_i32;
            if self.ac(source, table, state) {
                size = 1;
                if self.ac(source, table, state) {
                    size = 2;
                    state = if at <= split { 189 } else { 217 };
                    while self.ac(source, table, state) {
                        size = size.wrapping_shl(1);
                        if size == 0x8000 {
                            self.broken = true;
                            return;
                        }
                        state = state.wrapping_add(1);
                    }
                }
            }
            let mut value = size;
            while size > 1 {
                size >>= 1;
                if self.ac(source, table, state.wrapping_add(14)) {
                    value |= size;
                }
            }
            value = value.wrapping_add(1);
            put(block, at, if negative { value.wrapping_neg() } else { value }.wrapping_shl(low));
            at = at.wrapping_add(1);
        }
    }

    /// `start` から `end` までの交流の係数に、次のビットを足す。
    ///
    /// # 契約
    /// - 後: 0 でない係数は読んだビットだけ大きくなり、新しい係数は 1 ビットの値になる @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, (usize, usize, u32), &mut Block))]
    fn refine(&mut self, source: &mut Source<'_>, part: usize, (start, end, low): (usize, usize, u32), block: &mut Block) {
        let table = self.tables.get(part).map_or(0, |&(_, table)| usize::from(table));
        let unit = 1_i32.wrapping_shl(low);
        // 前の段の終わりの係数。
        let known = (1..=end).rev().find(|&at| super::at(block, at) != 0).unwrap_or(0);
        let mut at = start;
        while at <= end {
            let states = |at: usize| at.wrapping_sub(1).wrapping_mul(3);
            if at > known && self.ac(source, table, states(at)) {
                return;
            }
            loop {
                let value = super::at(block, at);
                if value != 0 {
                    if self.ac(source, table, states(at).wrapping_add(2)) {
                        put(block, at, if value < 0 { value.wrapping_sub(unit) } else { value.wrapping_add(unit) });
                    }
                    break;
                }
                if self.ac(source, table, states(at).wrapping_add(1)) {
                    let negative = self.even(source);
                    put(block, at, if negative { unit.wrapping_neg() } else { unit });
                    break;
                }
                at = at.wrapping_add(1);
                if at > end {
                    self.broken = true;
                    return;
                }
            }
            at = at.wrapping_add(1);
        }
    }
}
