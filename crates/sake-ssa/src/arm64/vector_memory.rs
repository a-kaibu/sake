//! V レジスタとメモリの間の命令の持ち上げ。
//!
//! 読み出しは 16 バイト (端は 8 バイト) ずつに分ける。途中で失敗しても、読んだことは外から見えない。書き込みは、一つの作用で書ける
//! 32 バイトまでの命令だけを持ち上げる ([`lifted`])。

use alloc::vec::Vec;

use sake_arm64::inst::{Lane, Layout, MemSize, VectorMemory};
use sake_arm64::{Span, Vreg};

use crate::build::Breadth;
use crate::exact::Floats;
use crate::ir::vector::{Half, Packed};
use crate::ir::{Bin, V128, Value};

use super::exec::ArmExec;
use super::vector::{full, size, small, width};
use super::{Data, Effect};

/// 持ち上げる命令か。
///
/// # 契約
/// - 後: 読み出しか、一つの作用で書ける書き込みなら真 @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub(super) const fn lifted(inst: VectorMemory) -> bool {
    match inst {
        VectorMemory::StoreStructure { layout, .. } => layout.bytes().is_power_of_two() && layout.bytes() <= 32,
        VectorMemory::Load { .. } | VectorMemory::Store { .. } | VectorMemory::LoadPair { .. } | VectorMemory::StorePair { .. } | VectorMemory::LoadStructure { .. } => true,
    }
}

/// 要素の大きさ。
///
/// # 契約
/// - 後: 同じバイト数の大きさ
const fn element_size(lane: Lane) -> MemSize {
    match lane {
        Lane::B => MemSize::B1,
        Lane::H => MemSize::B2,
        Lane::S => MemSize::B4,
        Lane::D => MemSize::B8,
    }
}

/// 8 バイトまでの大きさ。
///
/// # 契約
/// - 拒む: 16 バイトなら `None`
/// - 後: 同じバイト数の大きさ
const fn word_size(size: Span) -> Option<MemSize> {
    match size {
        Span::B1 => Some(MemSize::B1),
        Span::B2 => Some(MemSize::B2),
        Span::B4 => Some(MemSize::B4),
        Span::B8 => Some(MemSize::B8),
        Span::B16 => None,
    }
}

/// 並びの、メモリの中の `at` 番目の要素が置かれる所 (レジスタの順番、要素の番号)。
///
/// # 契約
/// - 前: `count` も `members` も 0 でない @caller
/// - 後: `members` 個ずつの組が並び、組の中の順番がレジスタ、組の順番が要素。`count` 組ごとに次のレジスタへ進む
///
/// 篩型で絞らない: 数は解読の表の値
#[flux_rs::spec(fn(u8, u8, u8) -> (u8, u8))]
const fn spot(count: u8, members: u8, at: u8) -> (u8, u8) {
    let (row, member) = match (at.checked_div(members), at.checked_rem(members)) {
        (Some(row), Some(member)) => (row, member),
        (None, _) | (_, None) => (0, 0),
    };
    match (row.checked_div(count), row.checked_rem(count)) {
        (Some(group), Some(index)) => (group.wrapping_add(member), index),
        (None, _) | (_, None) => (member, 0),
    }
}

impl ArmExec<'_> {
    /// V レジスタとメモリの間の命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 ([`lifted`] が偽) なら `None`
    /// - 後: 参照実行器の vector_memory::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn vector_memory(&mut self, inst: VectorMemory) -> Option<()> {
        match inst {
            VectorMemory::Load { size, rt, at } => {
                let (addr, base) = self.resolve(at);
                let value = match word_size(size) {
                    Some(size) => {
                        let low = self.load(size, addr);
                        self.low_half(low)
                    }
                    None => self.load_vector(addr, 0),
                };
                self.write_back(base);
                self.set_v(rt, value);
            }
            VectorMemory::Store { size, rt, at } => {
                let (addr, base) = self.resolve(at);
                let value = self.v(rt);
                let data = match word_size(size) {
                    Some(size) => Data::One(size, self.half(value, Half::Low)),
                    None => Data::Vector(value),
                };
                self.store(addr, data);
                self.write_back(base);
            }
            VectorMemory::LoadPair { size, rt, rt2, at } => {
                let (addr, base) = self.resolve(at);
                let [first, second] = match size {
                    Span::B16 => [0, 16].map(|offset| self.load_vector(addr, offset)),
                    Span::B8 => {
                        let whole = self.load_vector(addr, 0);
                        [Half::Low, Half::High].map(|half| {
                            let low = self.half(whole, half);
                            self.low_half(low)
                        })
                    }
                    Span::B1 | Span::B2 | Span::B4 => {
                        let joined = self.load(MemSize::B8, addr);
                        let low = self.b.bin_c(Bin::And, joined, MemSize::B4.cover::<u64>());
                        let high = self.b.bin_n(Bin::Shr, joined, 32);
                        [low, high].map(|low| self.low_half(low))
                    }
                };
                self.write_back(base);
                self.set_v(rt, first);
                self.set_v(rt2, second);
            }
            VectorMemory::StorePair { size, rt, rt2, at } => {
                let (addr, base) = self.resolve(at);
                let values = [self.v(rt), self.v(rt2)];
                let data = match size {
                    Span::B16 => Data::Pair(values),
                    Span::B8 => Data::Vector(self.arranged(Lane::D, values, |at| at.wrapping_mul(2))),
                    Span::B1 | Span::B2 | Span::B4 => {
                        let joined = self.arranged(Lane::S, values, |at| at.wrapping_mul(4));
                        Data::One(MemSize::B8, self.half(joined, Half::Low))
                    }
                };
                self.store(addr, data);
                self.write_back(base);
            }
            VectorMemory::LoadStructure { layout, rt, at } => {
                let (addr, base) = self.resolve(at);
                self.load_structure(layout, rt, addr);
                self.write_back(base);
            }
            VectorMemory::StoreStructure { layout, rt, at } => {
                let (addr, base) = self.resolve(at);
                let data = self.structure(layout, rt)?;
                self.store(addr, data);
                self.write_back(base);
            }
        }
        Some(())
    }

    /// `addr` から `offset` だけ後の番地。
    ///
    /// # 契約
    /// - 後: 番地の和
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 変位はどの値でも (番地は回る)
    #[flux_rs::spec(fn(&mut Self, Value, u64) -> Value)]
    fn after(&mut self, addr: Value, offset: u64) -> Value {
        if offset == 0 { addr } else { self.b.bin_c(Bin::Add, addr, offset) }
    }

    /// 番地 `addr` + `offset` の 16 バイトを読む。
    ///
    /// # 契約
    /// - 後: 読んだ値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 変位はどの値でも (番地は回る)
    #[flux_rs::spec(fn(&mut Self, Value, u64) -> V128)]
    fn load_vector(&mut self, addr: Value, offset: u64) -> V128 {
        let addr = self.after(addr, offset);
        V128(self.b.yielding(Effect::LoadVector { addr }))
    }

    /// 要素の並びの読み出し。
    ///
    /// # 契約
    /// - 後: 参照実行器の read と同じ
    /// - 変える: self
    fn load_structure(&mut self, layout: Layout, rt: Vreg, addr: Value) {
        match layout {
            Layout::Whole { shape, groups, members } => {
                let pieces = self.load_pieces(addr, layout.bytes());
                let (count, step) = (small(shape.count), small(members));
                for register in 0..groups.wrapping_mul(members) {
                    // 逆引き: このレジスタの要素が、メモリの中の何番目か。
                    let total = small(shape.count.wrapping_mul(groups).wrapping_mul(members));
                    let place = |index: u8| (0..total).find(|at| spot(count, step, *at) == (small(register), index)).unwrap_or(0);
                    let value = self.picked(shape.lane, &pieces, place);
                    self.finish(shape, rt.after(register), value);
                }
            }
            Layout::One { lane, index, members } => {
                let elements: Vec<Value> = (0..members).map(|member| self.load_element(lane, addr, member)).collect();
                for (member, element) in (0..members).zip(elements) {
                    self.insert(lane, index, rt.after(member), element);
                }
            }
            Layout::Replicate { shape, members } => {
                let elements: Vec<Value> = (0..members).map(|member| self.load_element(shape.lane, addr, member)).collect();
                for (member, element) in (0..members).zip(elements) {
                    let value = self.packed(Packed::Splat(width(shape.lane), element));
                    self.finish(shape, rt.after(member), value);
                }
            }
        }
    }

    /// 番地 `addr` からの `member` 番目の要素を読む。
    ///
    /// # 契約
    /// - 後: 0 で広げた要素
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 番号はどの値でも (番地は回る)
    #[flux_rs::spec(fn(&mut Self, Lane, Value, u32) -> Value)]
    fn load_element(&mut self, lane: Lane, addr: Value, member: u32) -> Value {
        let addr = self.after(addr, u64::from(member).wrapping_mul(u64::from(size(lane))));
        self.load(element_size(lane), addr)
    }

    /// 番地 `addr` からの `bytes` バイトを、16 バイトずつの値に読む。
    ///
    /// # 契約
    /// - 前: `bytes` は 8 の倍数 @caller
    /// - 後: 16 バイトごとの値。最後が 8 バイトなら、その上位は 0
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 長さは解読の表の値
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Vec<V128>)]
    fn load_pieces(&mut self, addr: Value, bytes: u32) -> Vec<V128> {
        (0..bytes)
            .step_by(16)
            .map(|offset| {
                if bytes.wrapping_sub(offset) >= 16 {
                    return self.load_vector(addr, u64::from(offset));
                }
                let at = self.after(addr, u64::from(offset));
                let low = self.load(MemSize::B8, at);
                self.low_half(low)
            })
            .collect()
    }

    /// 値の列 `pieces` を続く要素の並びと見て、要素ごとに `place` の番号の要素を集める。
    ///
    /// # 契約
    /// - 前: `pieces` は空でない @caller
    /// - 後: 要素ごとに、列の `place` の番号の要素
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列の長さはどの値でも (無い番号の要素には前の値が残る)
    #[flux_rs::spec(fn<F>(&mut Self, Lane, &[V128], F) -> V128)]
    fn picked<F: Fn(u8) -> u8>(&mut self, lane: Lane, pieces: &[V128], place: F) -> V128 {
        let whole = full(lane);
        let piece = |at: u8| place(at).checked_div(whole).unwrap_or(0);
        let within = |at: u8| place(at).checked_rem(whole).unwrap_or(0);
        let mut value: Option<V128> = None;
        for (number, from) in (0u8..).zip(pieces) {
            if (0..whole).all(|at| piece(at) != number) {
                continue;
            }
            value = Some(match value {
                None => self.arranged(lane, [*from; 2], within),
                Some(before) => self.arranged(lane, [before, *from], |at| if piece(at) == number { within(at).wrapping_add(whole) } else { at }),
            });
        }
        match value {
            Some(value) => value,
            None => self.constant(0),
        }
    }

    /// 要素の並びの書き込みの値。
    ///
    /// # 契約
    /// - 拒む: 一つの作用で書けない長さなら `None`
    /// - 後: 参照実行器が書くバイトの並び
    /// - 変える: self
    fn structure(&mut self, layout: Layout, rt: Vreg) -> Option<Data> {
        let (lane, first, count, members, used) = match layout {
            Layout::Whole { shape, groups, members } => (shape.lane, 0, shape.count, members, groups.wrapping_mul(members)),
            Layout::One { lane, index, members } => (lane, index, 1, members, members),
            Layout::Replicate { shape, members } => (shape.lane, 0, 1, members, members),
        };
        let registers: Vec<V128> = (0..used).map(|register| self.v(rt.after(register))).collect();
        let whole = full(lane);
        let mut piece = |number: u8| {
            self.picked(lane, &registers, |at| {
                let (register, index) = spot(small(count), small(members), number.wrapping_mul(whole).wrapping_add(at));
                register.wrapping_mul(whole).wrapping_add(index).wrapping_add(small(first))
            })
        };
        let low = piece(0);
        let size = match layout.bytes() {
            32 => return Some(Data::Pair([low, piece(1)])),
            16 => return Some(Data::Vector(low)),
            8 => MemSize::B8,
            4 => MemSize::B4,
            2 => MemSize::B2,
            1 => MemSize::B1,
            _ => return None,
        };
        Some(Data::One(size, self.half(low, Half::Low)))
    }
}
