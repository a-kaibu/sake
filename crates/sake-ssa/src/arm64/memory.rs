//! メモリに触れる命令の持ち上げ。

use sake_arm64::inst::{Address, AtomicOp, MemSize, Memory, Widen, Writeback};
use sake_arm64::{Gpr, Size, Span};

use crate::build::Breadth;
use crate::ir::{Bin, Value};

use super::exec::ArmExec;
use super::{Data, Effect};

/// 二つの続くレジスタを一度に読み書きするときの、一つ分の大きさ。
///
/// # 契約
/// - 後: 幅と同じバイト数の大きさ
const fn one(size: Size) -> MemSize {
    match size {
        Size::W => MemSize::B4,
        Size::X => MemSize::B8,
    }
}

/// 二つの続くレジスタの大きさ。
///
/// # 契約
/// - 後: 幅の倍のバイト数の大きさ
const fn both(size: Size) -> Span {
    match size {
        Size::W => Span::B8,
        Size::X => Span::B16,
    }
}

impl ArmExec<'_> {
    /// 番地 `addr` から読む。
    ///
    /// # 契約
    /// - 後: 読み出しの作用を足し、0 で広げた値
    /// - 変える: self.b
    pub(super) fn load(&mut self, size: MemSize, addr: Value) -> Value {
        self.b.yielding(Effect::Load { size, addr })
    }

    /// 番地 `addr` から続く二つを読む。
    ///
    /// # 契約
    /// - 後: 読み出しの作用を足し、番地の小さい側と大きい側の値 (幅の外は 0)
    /// - 変える: self.b
    #[flux_rs::spec(fn(&mut Self, Size, Value) -> [Value; _])]
    fn load_pair(&mut self, size: Size, addr: Value) -> [Value; 2] {
        match size {
            Size::W => {
                let joined = self.load(MemSize::B8, addr);
                [self.cut(Size::W, joined), self.b.bin_n(Bin::Shr, joined, 32)]
            }
            Size::X => {
                let low = self.load(MemSize::B8, addr);
                let above = self.b.bin_n(Bin::Add, addr, 8);
                [low, self.load(MemSize::B8, above)]
            }
        }
    }

    /// 続く二つの値を一度に書く形。
    ///
    /// # 契約
    /// - 後: 番地の小さい側から `values` を並べた 8 か 16 バイト
    /// - 変える: self.b
    #[flux_rs::spec(fn(&mut Self, Size, [Value; _]) -> Data)]
    fn joined(&mut self, size: Size, values: [Value; 2]) -> Data {
        match size {
            Size::W => {
                let [low, high] = values;
                let low = self.cut(Size::W, low);
                let high = self.b.bin_n(Bin::Shl, high, 32);
                Data::One(MemSize::B8, self.b.bin(Bin::Or, low, high))
            }
            Size::X => Data::Two(values),
        }
    }

    /// 命令の最後に、`addr` へ `data` を書く作用を置く。
    ///
    /// # 契約
    /// - 後: 条件の無い書き込みを命令の最後の作用にする
    /// - 変える: self.store
    pub(super) const fn store(&mut self, addr: Value, data: Data) {
        self.store = Some(Effect::Store { addr, data, when: None });
    }

    /// 番地の基になるレジスタ。SP が 16 の倍数でなければ、命令は完了しない。
    ///
    /// # 契約
    /// - 後: `rn` の値。SP なら、16 の倍数でなければ完了しない作用を足す (既に分かっていれば足さない)
    /// - 変える: self
    fn base(&mut self, rn: Gpr) -> Value {
        let at = self.reg(rn);
        if rn == Gpr::Sp && !self.now.sp_aligned {
            self.check(at, 16);
            self.now.sp_aligned = true;
        }
        at
    }

    /// 番地 `at` が `bytes` (2 の冪) の倍数でなければ、命令は完了しない。
    ///
    /// # 契約
    /// - 後: `at` が倍数でなければ完了しない作用を足す
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 大きさの表の値 (2 の冪)
    #[flux_rs::spec(fn(&mut Self, Value, u64))]
    fn check(&mut self, at: Value, bytes: u64) {
        if bytes > 1 {
            let when = self.b.bin_c(Bin::And, at, bytes.wrapping_sub(1));
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 触れる大きさに揃っていなければならない番地。
    ///
    /// # 契約
    /// - 後: `rn` の値。`span` に揃っていなければ完了しない作用を足す
    /// - 変える: self
    fn aligned(&mut self, rn: Gpr, span: Span) -> Value {
        let at = self.base(rn);
        self.check(at, span.bytes());
        at
    }

    /// 触れる番地と、番地の基になるレジスタの新しい値 (書くなら、SP が 16 の倍数のままかも)。
    ///
    /// # 契約
    /// - 後: 参照実行器の resolve と同じ
    /// - 変える: self
    pub(super) fn resolve(&mut self, at: Address) -> (Value, Option<(Gpr, Value, bool)>) {
        match at {
            Address::Literal(offset) => (self.b.c(self.pc.wrapping_add(offset)), None),
            Address::Index { rn, rm, extend, amount } => {
                let start = self.base(rn);
                let index = self.reg(rm);
                let index = self.extend(extend, index, amount);
                (self.b.bin(Bin::Add, start, index), None)
            }
            Address::AfterIndex { rn, rm } => {
                let start = self.base(rn);
                let by = self.reg(rm);
                let moved = self.b.bin(Bin::Add, start, by);
                (start, Some((rn, moved, false)))
            }
            Address::Offset { rn, offset, writeback } => {
                let start = self.base(rn);
                let moved = if offset == 0 { start } else { self.b.bin_c(Bin::Add, start, offset) };
                let aligned = self.stays_aligned(rn, offset);
                match writeback {
                    Writeback::None => (moved, None),
                    Writeback::Before => (moved, Some((rn, moved, aligned))),
                    Writeback::After => (start, Some((rn, moved, aligned))),
                }
            }
        }
    }

    /// 番地の基になるレジスタを書く。
    ///
    /// # 契約
    /// - 後: 新しい値があれば書く
    /// - 変える: self
    pub(super) fn write_back(&mut self, base: Option<(Gpr, Value, bool)>) {
        if let Some((rn, value, aligned)) = base {
            self.set(rn, Size::X, value);
            if rn == Gpr::Sp {
                self.now.sp_aligned = aligned;
            }
        }
    }

    /// 読んだ値を広げる。
    ///
    /// # 契約
    /// - 後: 参照実行器の widened と同じ
    /// - 変える: self.b
    fn widened(&mut self, widen: Widen, size: MemSize, value: Value) -> Value {
        match widen {
            Widen::Zero => value,
            Widen::Sign(to) => {
                let value = self.b.sign_extend(size, value);
                self.cut(to, value)
            }
        }
    }

    /// メモリに触れる命令。
    ///
    /// # 契約
    /// - 後: 参照実行器の memory::execute と同じ @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn memory(&mut self, inst: Memory) {
        match inst {
            Memory::Load { size, widen, rt, at } => {
                let (addr, base) = self.resolve(at);
                let value = self.load(size, addr);
                let value = self.widened(widen, size, value);
                self.write_back(base);
                self.set(rt, Size::X, value);
            }
            Memory::Store { size, rt, at } => {
                let (addr, base) = self.resolve(at);
                let value = self.reg(rt);
                self.store(addr, Data::One(size, value));
                self.write_back(base);
            }
            Memory::LoadPair { size, widen, rt, rt2, at } => {
                let (addr, base) = self.resolve(at);
                let [low, high] = self.load_pair(size, addr);
                let (low, high) = (self.widened(widen, one(size), low), self.widened(widen, one(size), high));
                self.write_back(base);
                self.set(rt, Size::X, low);
                self.set(rt2, Size::X, high);
            }
            Memory::StorePair { size, rt, rt2, at } => {
                let (addr, base) = self.resolve(at);
                let values = [self.reg(rt), self.reg(rt2)];
                let data = self.joined(size, values);
                self.store(addr, data);
                self.write_back(base);
            }
            Memory::LoadAcquire { size, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let value = self.load(size, addr);
                self.set(rt, Size::X, value);
            }
            Memory::StoreRelease { size, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let value = self.reg(rt);
                self.store(addr, Data::One(size, value));
            }
            Memory::LoadExclusive { size, order: _, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let value = self.load(size, addr);
                self.hold(addr, size.span());
                self.set(rt, Size::X, value);
            }
            Memory::LoadExclusivePair { size, order: _, rt, rt2, rn } => {
                let addr = self.aligned(rn, both(size));
                let [low, high] = self.load_pair(size, addr);
                self.hold(addr, both(size));
                self.set(rt, Size::X, low);
                self.set(rt2, Size::X, high);
            }
            Memory::StoreExclusive { size, order: _, rs, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let value = self.reg(rt);
                self.store_exclusive(rs, addr, Data::One(size, value));
            }
            Memory::StoreExclusivePair { size, order: _, rs, rt, rt2, rn } => {
                let addr = self.aligned(rn, both(size));
                let values = [self.reg(rt), self.reg(rt2)];
                let data = self.joined(size, values);
                self.store_exclusive(rs, addr, data);
            }
            Memory::Atomic { op, size, order: _, rs, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let old = self.load(size, addr);
                let operand = self.reg(rs);
                let new = self.combine(op, size, old, operand);
                self.store(addr, Data::One(size, new));
                self.set(rt, Size::X, old);
            }
            Memory::CompareSwap { size, order: _, rs, rt, rn } => {
                let addr = self.aligned(rn, size.span());
                let old = self.load(size, addr);
                let (expected, new) = (self.reg(rs), self.reg(rt));
                let expected = self.b.bin_c(Bin::And, expected, size.cover());
                let same = self.b.bin(Bin::Eq, old, expected);
                let chosen = self.b.select(same, new, old);
                self.store(addr, Data::One(size, chosen));
                self.set(rs, Size::X, old);
            }
            Memory::CompareSwapPair { size, order: _, rs, rt, rn } => {
                let addr = self.aligned(rn, both(size));
                let [low, high] = self.load_pair(size, addr);
                let (first, second) = (self.part(size, rs.low), self.part(size, rs.high));
                let (first, second) = (self.b.bin(Bin::Xor, low, first), self.b.bin(Bin::Xor, high, second));
                let differs = self.b.bin(Bin::Or, first, second);
                let new = [self.reg(rt.low), self.reg(rt.high)];
                let [new_low, new_high] = new;
                let chosen = [self.b.select(differs, low, new_low), self.b.select(differs, high, new_high)];
                let data = self.joined(size, chosen);
                self.store(addr, data);
                self.set(rs.low, Size::X, low);
                self.set(rs.high, Size::X, high);
            }
        }
    }

    /// 番地 `addr` に排他の印をつける。
    ///
    /// # 契約
    /// - 後: `addr` から `span` の印をつける
    /// - 変える: self
    fn hold(&mut self, addr: Value, span: Span) {
        self.now.held = [addr, self.b.c(span.bytes())];
    }

    /// 排他の印が合えば書き、`rs` に書かなかったか (0 か 1) を置いて、印を消す。
    ///
    /// # 契約
    /// - 後: 参照実行器の store_exclusive と同じ
    /// - 変える: self
    fn store_exclusive(&mut self, rs: Gpr, addr: Value, data: Data) {
        let [held, bytes] = self.now.held;
        let there = self.b.bin(Bin::Eq, held, addr);
        let whole = self.b.bin_c(Bin::Eq, bytes, data.bytes());
        let when = self.b.bin(Bin::And, there, whole);
        self.store = Some(Effect::Store { addr, data, when: Some(when) });
        self.release();
        let failed = self.b.not1(when);
        self.set(rs, Size::W, failed);
    }

    /// 不可分な命令がメモリに書く値 (大きさの外のビットは意味を持たない)。
    ///
    /// # 契約
    /// - 後: 大きさの中のビットが、参照実行器の combine と同じ値
    /// - 変える: self.b
    fn combine(&mut self, op: AtomicOp, size: MemSize, old: Value, operand: Value) -> Value {
        let greater = match op {
            AtomicOp::Add => return self.b.bin(Bin::Add, old, operand),
            AtomicOp::Clear => {
                let kept = self.b.bin_c(Bin::Xor, operand, u64::MAX);
                return self.b.bin(Bin::And, old, kept);
            }
            AtomicOp::Xor => return self.b.bin(Bin::Xor, old, operand),
            AtomicOp::Set => return self.b.bin(Bin::Or, old, operand),
            AtomicOp::Swap => return operand,
            AtomicOp::SignedMax | AtomicOp::SignedMin => {
                let (x, y) = (self.b.sign_extend(size, old), self.b.sign_extend(size, operand));
                self.b.bin(Bin::Slt, y, x)
            }
            AtomicOp::UnsignedMax | AtomicOp::UnsignedMin => {
                let y = self.b.bin_c(Bin::And, operand, size.cover());
                self.b.bin(Bin::Ult, y, old)
            }
        };
        match op {
            AtomicOp::SignedMin | AtomicOp::UnsignedMin => self.b.select(greater, operand, old),
            AtomicOp::SignedMax | AtomicOp::UnsignedMax | AtomicOp::Add | AtomicOp::Clear | AtomicOp::Xor | AtomicOp::Set | AtomicOp::Swap => self.b.select(greater, old, operand),
        }
    }
}
