//! ビットの走査、シフト、回転。

use sake_cpu::Flags;
use crate::ir::{Bin, Node, Un, Value};
use crate::isa::{Isa, Word};
use super::{Breadth, Builder};

/// 持ち上げるシフト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift3 {
    Shl,
    Shr,
    Sar,
}

impl<M: Isa> Builder<M> {
    /// `alu::bit_scan`: 見つけた位置 (`a` が 0 なら意味の無い値) と、`a` が 0 か (0 か 1) と、STATUS の
    /// フラグの値 (ZF は `a` が 0 のとき立ち、他の状態フラグ (未定義) は参照実行器と同じく 0)。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::bit_scan と同じ (`a` が 0 でなければ最も下 (`reverse` なら最も上) の 1 のビットの位置, `a` が 0 なら 1, STATUS のフラグの値) @test(bit_scans_keep_the_destination_when_the_source_is_zero) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(crate) fn bit_scan(&mut self, reverse: bool, width: impl Breadth, a: Value) -> (Value, Value, Value) {
        let a = self.bin_c(Bin::And, a, width.cover());
        let zero = self.bin_n(Bin::Eq, a, 0);
        // 上から探す位置は 31 - (上から続く 0 の数)。0 でない値の数は 0 から 31 なので、31 との排他的和と同じ。
        let found = if reverse {
            let leading = self.intern(Node::Un(Un::Clz, a));
            self.bin_n(Bin::Xor, leading, M::Word::BITS.wrapping_sub(1))
        } else {
            self.intern(Node::Un(Un::Ctz, a))
        };
        let flags = self.compose(&[(zero, Flags::ZF)]);
        (found, zero, flags)
    }

    /// `alu::double_shift` の SHLD・SHRD (幅は一語かその半分の 32・64 ビット): 結果と STATUS のフラグの値。回数 `count` は
    /// 幅未満で、0 なら結果は `a` (フラグは呼び出し側が回数を見て選ぶ)。
    ///
    /// # 契約
    /// - 前: `width` は 32 か 64 ビット、`a` と `b` はその幅の中、`count` は幅未満 @caller
    /// - 後: sake-cpu の alu::double_shift と同じ (結果, STATUS のフラグの値) @test(lifted_double_shifts_match_the_reference_for_every_count) @test(x64_runs_match_the_reference_at_every_budget)
    pub(crate) fn double_shift(&mut self, left: bool, width: impl Breadth, a: Value, b: Value, count: Value) -> (Value, Value) {
        let inside = M::Word::from(width.bits().wrapping_sub(1));
        // 空いた所へ入る値は、反対向きに「幅 - 回数」だけ動かした b。1 と「幅 - 1 - 回数」に分けると、回数が 0 のとき 0 になる。
        let rest = self.bin_c(Bin::Xor, count, inside);
        let (kept, filled, out) = if left {
            let half = self.bin_n(Bin::Shr, b, 1);
            let over = self.bin_n(Bin::Shr, a, 1);
            (self.bin(Bin::Shl, a, count), self.bin(Bin::Shr, half, rest), self.bin(Bin::Shr, over, rest))
        } else {
            let last = self.bin_n(Bin::Sub, count, 1);
            let twice = self.bin_n(Bin::Shl, b, 1);
            (self.bin(Bin::Shr, a, count), self.bin(Bin::Shl, twice, rest), self.bin(Bin::Shr, a, last))
        };
        let joined = self.bin(Bin::Or, kept, filled);
        let result = self.bin_c(Bin::And, joined, width.cover());
        let carry = self.bit(out, 0);
        let changed = self.bin(Bin::Xor, a, result);
        let overflow = self.msb(width, changed);
        let [sf, zf, pf] = self.szp(width, result);
        let flags = self.compose(&[(carry, Flags::CF), pf, zf, sf, (overflow, Flags::OF)]);
        (result, flags)
    }

    /// `alu::shift` の SHL・SHR・SAR (回数 `count` は 1 から 31。0 の場合は呼び出し側が選ぶ)。
    /// 結果と STATUS のフラグの値。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::shift の SHL・SHR・SAR と同じ式の (結果, STATUS のフラグの値)。`count` が 1 から 31 のときに正しい @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn shift(&mut self, op: Shift3, width: impl Breadth, a: Value, count: Value) -> (Value, Value) {
        let bits = self.c(M::Word::from(width.bits()));
        let less = self.bin_n(Bin::Sub, count, 1);
        let (r, cf, of) = match op {
            Shift3::Shl => {
                let shifted = self.bin(Bin::Shl, a, count);
                let r = self.bin_c(Bin::And, shifted, width.cover());
                // 押し出されたビットは a のビット (幅 - 回数)。回数が幅を超えれば 0。
                let at = self.bin(Bin::Sub, bits, count);
                let out = self.bin(Bin::Shr, a, at);
                let out = self.bin_n(Bin::And, out, 1);
                let beyond = self.bin(Bin::Ult, bits, count);
                let zero = self.c(M::Word::from(0));
                let cf = self.select(beyond, zero, out);
                let top = self.msb(width, r);
                let of = self.bin(Bin::Xor, top, cf);
                (r, cf, of)
            }
            Shift3::Shr => {
                let out = self.bin(Bin::Shr, a, less);
                let cf = self.bin_n(Bin::And, out, 1);
                let r = self.bin(Bin::Shr, a, count);
                let of = self.msb(width, a);
                (r, cf, of)
            }
            Shift3::Sar => {
                let wide = self.sign_extend(width, a);
                let out = self.bin(Bin::Sar, wide, less);
                let cf = self.bin_n(Bin::And, out, 1);
                let shifted = self.bin(Bin::Sar, wide, count);
                let r = self.bin_c(Bin::And, shifted, width.cover());
                let of = self.c(M::Word::from(0));
                (r, cf, of)
            }
        };
        let [sf, zf, pf] = self.szp(width, r);
        let flags = self.compose(&[(cf, Flags::CF), pf, zf, sf, (of, Flags::OF)]);
        (r, flags)
    }

    /// `alu::shift` の ROL・ROR (回数 `count` は命令の 5 ビット (幅 64 は 6 ビット) に切ったもの)。`a` は幅に切った値。結果と CF・OF の
    /// 値 (回数が 0 のときのフラグは呼び出し側が捨てる)。
    ///
    /// # 契約
    /// - 後: sake-cpu の alu::shift の ROL・ROR と同じ式の (結果, CF・OF の値)。回数を幅で割った余りだけ回す @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(rotates_match_the_reference_for_every_count)
    pub(crate) fn rotate(&mut self, left: bool, width: impl Breadth, a: Value, count: Value) -> (Value, Value) {
        // 余りが 0 なら、反対向きのシフトは全てを押し出すか (幅が語より狭い) 動かさない (幅が語と同じ) ので、二つの和は
        // 元の値のままになる。
        let bits = width.bits();
        let by = self.bin_c(Bin::And, count, M::Word::from(bits.wrapping_sub(1)));
        let whole = self.c(M::Word::from(bits));
        let back = self.bin(Bin::Sub, whole, by);
        let (up, down) = if left { (by, back) } else { (back, by) };
        let up = self.bin(Bin::Shl, a, up);
        let down = self.bin(Bin::Shr, a, down);
        let turned = self.bin(Bin::Or, up, down);
        let result = self.bin_c(Bin::And, turned, width.cover());
        let top = self.msb(width, result);
        // 左なら最下位へ、右なら最上位へ入ったビットが CF。OF は左なら最上位と CF、右なら上の二つのビットの排他的和。
        let (carry, other) = if left {
            let low = self.bit(result, 0);
            (low, low)
        } else {
            (top, self.bit(result, bits.saturating_sub(2)))
        };
        let overflow = self.bin(Bin::Xor, top, other);
        let flags = self.compose(&[(carry, Flags::CF), (overflow, Flags::OF)]);
        (result, flags)
    }
}
