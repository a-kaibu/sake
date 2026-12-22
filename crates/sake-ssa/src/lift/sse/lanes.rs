//! SSE2 の欄の移動・並べ替え・即値のシフト・整数の欄の演算の持ち上げ。どれも XMM の 32 ビットの欄の読み書きと
//! 32 ビットの値の演算だけで表す (新しい作用は要らない)。
//!
//! 読み出しは全て書き込みより先に置き、書くのは値が変わりうる欄だけにする: 64 ビットの半分を丸ごと移す形
//! (UNPCKLPD・MOVLPD・SHUFPD など) は、最適化の段が半分の局所変数の写し一つにする。

use alloc::vec::Vec;

use sake_cpu::RegBits;
use sake_cpu::inst::sse::{Half, Int, Lane, Shift, Shuffle, Xmm};

use super::super::Exec;
use crate::ir::{Bin, Span, Value};

/// 欄を選んで読む相手: XMM は選んだ欄だけを読み、メモリは一度に読んだ欄から選ぶ。
#[derive(Clone, Copy, Debug)]
pub(super) enum Source {
    /// XMM レジスタ。
    Xmm(RegBits),
    /// メモリから読んだ欄 (下位から。8 バイトの読み出しの上の二つは 0)。
    Read([Value; 4]),
}

impl Exec<'_> {
    /// 欄を選んで読む相手 `src` を用意する。メモリなら大きさ `span` を一度に読む (`aligned` なら番地が 16 の倍数でなければ #GP)。
    ///
    /// # 契約
    /// - 後: レジスタなら何も足さず、メモリなら mem_lanes の作用を足し、その欄 (`span` の先は 0) を持つ相手を返す
    /// - 変える: self.b
    pub(super) fn sse_source(&mut self, src: Xmm, span: Span, aligned: bool) -> Source {
        match src {
            Xmm::Reg(reg) => Source::Xmm(reg),
            Xmm::Mem(mem) => {
                let zero = self.b.c(0);
                let mut lanes = [zero; 4];
                for (slot, value) in lanes.iter_mut().zip(self.mem_lanes(mem, span, aligned)) {
                    *slot = value;
                }
                Source::Read(lanes)
            }
        }
    }

    /// 相手 `from` の 32 ビットの欄 `lane` (下位 2 ビット)。
    ///
    /// # 契約
    /// - 後: XMM なら命令の前の欄の読み出しの作用を足してその値、メモリなら読んである欄の値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は下位 2 ビットだけを読むのでどの値でも
    #[flux_rs::spec(fn(&mut Self, Source, u8) -> Value)]
    pub(super) fn source_lane(&mut self, from: Source, lane: u8) -> Value {
        match from {
            Source::Xmm(reg) => self.xmm_load(reg, lane & 3),
            Source::Read([a, b, c, d]) => match lane & 3 {
                0 => a,
                1 => b,
                2 => c,
                _ => d,
            },
        }
    }

    /// MOVLPS・MOVHPS・MOVLPD・MOVHPD・MOVHLPS・MOVLHPS。レジスタへ書く形 (#UD) は持ち上げず `false`。
    ///
    /// # 契約
    /// - 後: 読む形は `xmm` の下か上の半分だけを、メモリの 8 バイト (MOVHLPS は `other` の上、MOVLHPS は下) にし、書く形は `xmm` の下か上の半分の 8 バイトの書き込みを控えて `true` @test(sse_blocks_match_the_reference)
    /// - 変える: self.b, self.store
    pub(super) fn move_half(&mut self, half: Half, xmm: RegBits, other: Xmm) -> bool {
        match half {
            Half::LoadLow | Half::LoadHigh => {
                let low = half == Half::LoadLow;
                // メモリの 8 バイトは下位の欄にあり、レジスタからは MOVHLPS が上位、MOVLHPS が下位を読む。
                let first = if low && matches!(other, Xmm::Reg(_)) { 2 } else { 0 };
                let source = self.sse_source(other, Span::Eight, false);
                let lanes = [self.source_lane(source, first), self.source_lane(source, first | 1)];
                self.xmm_write_from(xmm, if low { 0 } else { 2 }, &lanes);
                true
            }
            Half::StoreLow | Half::StoreHigh => {
                let Xmm::Mem(mem) = other else { return false };
                let first = if half == Half::StoreHigh { 2 } else { 0 };
                let lanes = [self.xmm_load(xmm, first), self.xmm_load(xmm, first | 1)];
                self.put_mem(mem, &lanes, false);
                true
            }
        }
    }

    /// UNPCKL*・PUNPCKL* (`first` が 0) と UNPCKH*・PUNPCKH* (`first` が 2): `dst` と `src` の欄 `first` からの 64 ビットを、幅 `lane` の
    /// 欄ごとに交互に並べる。
    ///
    /// # 契約
    /// - 前: `first` は 0 か 2 @caller
    /// - 後: `dst` を交互に並べた値にする (64 ビットの下半分では、変わらない `dst` の下位の半分を書かない) @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は下位 2 ビットだけを読むのでどの値でも
    #[flux_rs::spec(fn(&mut Self, Lane, u8, RegBits, Xmm))]
    pub(super) fn unpack(&mut self, lane: Lane, first: u8, dst: RegBits, src: Xmm) {
        let source = self.sse_source(src, Span::Sixteen, true);
        if lane == Lane::Q && first == 0 {
            let lanes = [self.source_lane(source, 0), self.source_lane(source, 1)];
            self.xmm_write_from(dst, 2, &lanes);
            return;
        }
        let a = [self.xmm_load(dst, first), self.xmm_load(dst, first | 1)];
        let b = [self.source_lane(source, first), self.source_lane(source, first | 1)];
        let ([a0, a1], [b0, b1]) = (a, b);
        let lanes = match lane {
            Lane::Q => [a0, a1, b0, b1],
            Lane::D => [a0, b0, a1, b1],
            Lane::W => {
                let ([l0, h0], [l1, h1]) = (self.words_paired(a0, b0), self.words_paired(a1, b1));
                [l0, h0, l1, h1]
            }
            Lane::B => {
                let ([l0, h0], [l1, h1]) = (self.bytes_paired(a0, b0), self.bytes_paired(a1, b1));
                [l0, h0, l1, h1]
            }
        };
        self.xmm_write(dst, &lanes);
    }

    /// 二つの 32 ビットの値の 16 ビットの欄を交互に並べた 64 ビット (下位・上位の 32 ビット)。
    ///
    /// # 契約
    /// - 後: 下位は b の下位 16 ビット:a の下位 16 ビット、上位は b の上位:a の上位
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Value, Value) -> [Value; 2])]
    fn words_paired(&mut self, a: Value, b: Value) -> [Value; 2] {
        let a_low = self.b.bin_c(Bin::And, a, 0xFFFF);
        let b_low = self.b.bin_c(Bin::Shl, b, 16);
        let a_high = self.b.bin_c(Bin::Shr, a, 16);
        let b_high = self.b.bin_c(Bin::And, b, 0xFFFF_0000);
        [self.b.bin(Bin::Or, a_low, b_low), self.b.bin(Bin::Or, a_high, b_high)]
    }

    /// 二つの 32 ビットの値のバイトを交互に並べた 64 ビット (下位・上位の 32 ビット)。
    ///
    /// # 契約
    /// - 後: 下位から a のバイト 0、b のバイト 0、a のバイト 1、… の順に並べた 8 バイト
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Value, Value) -> [Value; 2])]
    fn bytes_paired(&mut self, a: Value, b: Value) -> [Value; 2] {
        let a_high = self.b.bin_c(Bin::Shr, a, 16);
        let b_high = self.b.bin_c(Bin::Shr, b, 16);
        [(a, b), (a_high, b_high)].map(|(a, b)| {
            let a = self.bytes_spread(a);
            let b = self.bytes_spread(b);
            let b = self.b.bin_c(Bin::Shl, b, 8);
            self.b.bin(Bin::Or, a, b)
        })
    }

    /// 下位の二つのバイトを、二つの 16 ビットの欄へ 0 で広げた値。
    ///
    /// # 契約
    /// - 後: バイト 0 をビット 0 から、バイト 1 をビット 16 から置き、他は 0
    /// - 変える: self.b
    fn bytes_spread(&mut self, x: Value) -> Value {
        let low = self.b.bin_c(Bin::And, x, 0xFFFF);
        let moved = self.b.bin_c(Bin::Shl, low, 8);
        let both = self.b.bin(Bin::Or, low, moved);
        self.b.bin_c(Bin::And, both, 0x00FF_00FF)
    }

    /// SHUFPS・SHUFPD・PSHUFD・PSHUFLW・PSHUFHW: 即値 `order` で欄を選ぶ。
    ///
    /// # 契約
    /// - 後: `dst` を sake-cpu の `shuffle` と同じ欄の並びにする (PSHUFLW・PSHUFHW の変えない半分は `src` のまま写す) @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 即値は全ての値を受け付ける
    #[flux_rs::spec(fn(&mut Self, Shuffle, u8, RegBits, Xmm))]
    pub(super) fn shuffle(&mut self, kind: Shuffle, order: u8, dst: RegBits, src: Xmm) {
        let source = self.sse_source(src, Span::Sixteen, true);
        let old = Source::Xmm(dst);
        let picks = [order & 3, (order >> 2) & 3, (order >> 4) & 3, order >> 6];
        let [p0, p1, p2, p3] = picks;
        let lanes = match kind {
            Shuffle::Dwords => picks.map(|pick| self.source_lane(source, pick)),
            Shuffle::Singles => [self.source_lane(old, p0), self.source_lane(old, p1), self.source_lane(source, p2), self.source_lane(source, p3)],
            Shuffle::Doubles => {
                let (low, high) = ((order & 1) << 1, order & 2);
                [self.source_lane(old, low), self.source_lane(old, low | 1), self.source_lane(source, high), self.source_lane(source, high | 1)]
            }
            Shuffle::LowWords => {
                let pair = [self.source_lane(source, 0), self.source_lane(source, 1)];
                let [a, b] = self.words_picked(pair, picks);
                [a, b, self.source_lane(source, 2), self.source_lane(source, 3)]
            }
            Shuffle::HighWords => {
                let kept = [self.source_lane(source, 0), self.source_lane(source, 1)];
                let pair = [self.source_lane(source, 2), self.source_lane(source, 3)];
                let ([k0, k1], [a, b]) = (kept, self.words_picked(pair, picks));
                [k0, k1, a, b]
            }
        };
        self.xmm_write(dst, &lanes);
    }

    /// 64 ビット (下位・上位の 32 ビット) の 16 ビットの欄を `picks` の順に並べた 64 ビット。
    ///
    /// # 契約
    /// - 前: `picks` は 0 から 3 @caller
    /// - 後: 16 ビットの欄 i が `pair` の欄 `picks[i]` の 64 ビット
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は下位 2 ビットだけを読むのでどの値でも
    #[flux_rs::spec(fn(&mut Self, [Value; 2], [u8; 4]) -> [Value; 2])]
    fn words_picked(&mut self, pair: [Value; 2], picks: [u8; 4]) -> [Value; 2] {
        let [low, high] = pair;
        let [p0, p1, p2, p3] = picks;
        [[p0, p1], [p2, p3]].map(|[first, second]| {
            let from = |pick: u8| if pick & 2 == 0 { low } else { high };
            let bottom = if first & 1 == 0 { self.b.bin_c(Bin::And, from(first), 0xFFFF) } else { self.b.bin_c(Bin::Shr, from(first), 16) };
            let top = if second & 1 == 0 { self.b.bin_c(Bin::Shl, from(second), 16) } else { self.b.bin_c(Bin::And, from(second), 0xFFFF_0000) };
            self.b.bin(Bin::Or, bottom, top)
        })
    }

    /// XMM `dst` の四つの欄 (命令の前)。
    ///
    /// # 契約
    /// - 後: 欄 0 から 3 の読み出しの作用を足し、その値を下位から返す
    /// - 変える: self.b
    #[flux_rs::sig(fn(&mut Self, RegBits) -> [Value; 4])]
    fn whole(&mut self, dst: RegBits) -> [Value; 4] {
        [0, 1, 2, 3].map(|lane| self.xmm_load(dst, lane))
    }

    /// PSLLDQ・PSRLDQ: 128 ビットをバイト単位でずらす。
    ///
    /// # 契約
    /// - 後: `dst` を `count` バイトずらした値 (16 以上は全て 0) にする @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 即値は全ての値を受け付ける (16 以上は 0)
    #[flux_rs::spec(fn(&mut Self, bool, RegBits, u8))]
    pub(super) fn shift_bytes(&mut self, left: bool, dst: RegBits, count: u8) {
        let lanes = self.whole(dst);
        let result = self.shifted(left, &lanes, u32::from(count).saturating_mul(8));
        self.xmm_write(dst, &result);
    }

    /// 32 ビットの欄の並び `lanes` (下位から) を一つの大きな値として `by` ビットずらした値。外から入るビットは 0。
    ///
    /// # 契約
    /// - 後: `left` なら上へ、でなければ下へ `by` ビットずらした同じ長さの並び
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 量はどの値でも (並びの外は 0)
    #[flux_rs::spec(fn(&mut Self, bool, &[Value], u32) -> Vec<Value>)]
    fn shifted(&mut self, left: bool, lanes: &[Value], by: u32) -> Vec<Value> {
        let zero = self.b.c(0);
        let whole = (0..by >> 5).count();
        let bits = by & 31;
        // 欄 `at` から、ずらす元の向きへ `away` だけ離れた欄。
        let source = |at: usize, away: usize| {
            let from = if left { at.checked_sub(away) } else { at.checked_add(away) };
            from.and_then(|from| lanes.get(from)).copied().unwrap_or(zero)
        };
        let (near_op, far_op) = if left { (Bin::Shl, Bin::Shr) } else { (Bin::Shr, Bin::Shl) };
        (0..lanes.len())
            .map(|at| {
                let near = source(at, whole);
                if bits == 0 {
                    return near;
                }
                let far = source(at, whole.saturating_add(1));
                let near = self.b.bin_c(near_op, near, bits);
                let far = self.b.bin_c(far_op, far, 32u32.saturating_sub(bits));
                self.b.bin(Bin::Or, near, far)
            })
            .collect()
    }

    /// PSLL・PSRL・PSRA の即値の形: 幅 `lane` の欄ごとに `count` だけずらす。命令の無い 8 ビットと 64 ビットの算術の
    /// 形は `false`。
    ///
    /// # 契約
    /// - 後: 命令のある形なら `true` で、`dst` の欄ごとに、論理なら欄の幅以上で 0、算術なら符号で埋めてずらした値にする @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 即値は全ての値を受け付ける (欄の幅以上も決めている)
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, RegBits, u8) -> bool)]
    pub(super) fn shift_lanes(&mut self, op: Shift, lane: Lane, dst: RegBits, count: u8) -> bool {
        if op == Shift::Arithmetic && matches!(lane, Lane::B | Lane::Q) {
            return false;
        }
        let (count, width) = (u32::from(count), lane.bits());
        if op != Shift::Arithmetic && count >= width {
            let zero = self.b.c(0);
            self.xmm_write(dst, &[zero; 4]);
            return true;
        }
        // 符号で埋めるシフトは、欄の幅の一つ手前より多くずらしても同じ。
        let count = count.min(width.saturating_sub(1));
        let lanes = self.whole(dst);
        let result = if lane == Lane::Q {
            let left = op == Shift::Left;
            let [a, b, c, d] = lanes;
            let mut low = self.shifted(left, &[a, b], count);
            low.extend(self.shifted(left, &[c, d], count));
            low
        } else {
            lanes.into_iter().map(|value| self.shift_lane(op, lane, value, count)).collect()
        };
        self.xmm_write(dst, &result);
        true
    }

    /// 32 ビットの値の中の、幅 `lane` (B・W・D) の欄ごとのシフト。
    ///
    /// # 契約
    /// - 前: `count` は欄の幅より小さい @caller
    /// - 後: 欄ごとに `count` だけずらし、隣の欄から入ったビットを消した (算術なら欄の符号で埋めた) 値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 量の約束は呼ぶ側の文書 (欄の幅との関係はビット演算の性質)
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, Value, u32) -> Value)]
    fn shift_lane(&mut self, op: Shift, lane: Lane, value: Value, count: u32) -> Value {
        // 幅ごとの、一つの欄の全てのビットと、欄の下端のビットの並び。
        let (ones, bottoms) = match lane {
            Lane::B => (0xFF, 0x0101_0101u32),
            Lane::W => (0xFFFF, 0x0001_0001),
            Lane::D | Lane::Q => (u32::MAX, 1),
        };
        // 下位の `bits` ビットが立つ欄を並べたマスク。
        let mask = |kept: u32| bottoms.wrapping_mul(kept);
        match op {
            Shift::Left => {
                let moved = self.b.bin_c(Bin::Shl, value, count);
                self.b.bin_c(Bin::And, moved, mask(ones & ones.wrapping_shl(count)))
            }
            Shift::Right => {
                let moved = self.b.bin_c(Bin::Shr, value, count);
                self.b.bin_c(Bin::And, moved, mask(ones.wrapping_shr(count)))
            }
            Shift::Arithmetic if lane == Lane::D => self.b.bin_c(Bin::Sar, value, count),
            // 上の 16 ビットはそのまま、下の 16 ビットは上へ寄せて、どちらも 32 ビットの符号で埋めるシフトにする。
            Shift::Arithmetic => {
                let high = self.b.bin_c(Bin::Sar, value, count);
                let high = self.b.bin_c(Bin::And, high, 0xFFFF_0000);
                let low = self.b.bin_c(Bin::Shl, value, 16);
                let low = self.b.bin_c(Bin::Sar, low, count);
                let low = self.b.bin_c(Bin::Shr, low, 16);
                self.b.bin(Bin::Or, high, low)
            }
        }
    }

    /// PADDD・PADDQ・PSUBD・PSUBQ・PCMPEQD・PCMPGTD。他の演算は持ち上げず `false`。
    ///
    /// # 契約
    /// - 後: 持ち上げる演算なら `dst` の欄ごとに `dst op src` にして `true` @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    pub(super) fn int_lanes(&mut self, op: Int, lane: Lane, dst: RegBits, src: Xmm) -> bool {
        let wide = match (op, lane) {
            (Int::Add | Int::Sub, Lane::Q) => true,
            (Int::Add | Int::Sub | Int::Equal | Int::Greater, Lane::D) => false,
            _ => return false,
        };
        let source = self.sse_source(src, Span::Sixteen, true);
        let b = [0, 1, 2, 3].map(|at| self.source_lane(source, at));
        let a = self.whole(dst);
        let result = if wide {
            let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (a, b);
            let [low, high] = [([a0, a1], [b0, b1]), ([a2, a3], [b2, b3])].map(|(a, b)| self.quad(op == Int::Add, a, b));
            let ([r0, r1], [r2, r3]) = (low, high);
            [r0, r1, r2, r3]
        } else {
            let zero = self.b.c(0);
            let mut result = a;
            for (slot, value) in result.iter_mut().zip(b) {
                *slot = match op {
                    Int::Add => self.b.bin(Bin::Add, *slot, value),
                    Int::Sub => self.b.bin(Bin::Sub, *slot, value),
                    Int::Equal => {
                        let holds = self.b.bin(Bin::Eq, *slot, value);
                        self.b.bin(Bin::Sub, zero, holds)
                    }
                    _ => {
                        let holds = self.b.bin(Bin::Slt, value, *slot);
                        self.b.bin(Bin::Sub, zero, holds)
                    }
                };
            }
            result
        };
        self.xmm_write(dst, &result);
        true
    }

    /// 64 ビットの値 (下位・上位の 32 ビット) の足し算か引き算。
    ///
    /// # 契約
    /// - 後: `add` なら a + b、でなければ a - b (2^64 で回る)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, bool, [Value; 2], [Value; 2]) -> [Value; 2])]
    fn quad(&mut self, add: bool, a: [Value; 2], b: [Value; 2]) -> [Value; 2] {
        let ([a0, a1], [b0, b1]) = (a, b);
        let op = if add { Bin::Add } else { Bin::Sub };
        let low = self.b.bin(op, a0, b0);
        // 桁上がりは和が足した数より小さいとき、借りは引かれる数が引く数より小さいとき。
        let carry = if add { self.b.bin(Bin::Ult, low, b0) } else { self.b.bin(Bin::Ult, a0, b0) };
        let high = self.b.bin(op, a1, b1);
        [low, self.b.bin(op, high, carry)]
    }

    /// MOVMSKPS・MOVMSKPD・PMOVMSKB: 幅 `lane` (B・D・Q) の欄の最上位のビットを下位から並べた値。
    ///
    /// # 契約
    /// - 前: `lane` は W でない (16 ビットの欄の形の命令は無く、lifted が拒む) @caller
    /// - 後: ビット i が XMM `src` の欄 i の最上位のビット、他は 0 @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    pub(super) fn move_mask(&mut self, lane: Lane, src: RegBits) -> Value {
        // (読む 32 ビットの欄, 結果の中のビットの位置)
        let parts: &[(u8, u32)] = match lane {
            Lane::B => &[(0, 0), (1, 4), (2, 8), (3, 12)],
            Lane::W | Lane::D => &[(0, 0), (1, 1), (2, 2), (3, 3)],
            Lane::Q => &[(1, 0), (3, 1)],
        };
        let mut mask = self.b.c(0);
        for &(at, place) in parts {
            let value = self.xmm_load(src, at);
            let bits = if lane == Lane::B {
                // バイトの最上位のビットを 0・8・16・24 に置き、掛け算で上の 4 ビットへ集める (桁上がりは起きない)。
                let tops = self.b.bin_c(Bin::Shr, value, 7);
                let tops = self.b.bin_c(Bin::And, tops, 0x0101_0101);
                let gathered = self.b.bin_c(Bin::Mul, tops, 0x1020_4080);
                self.b.bin_c(Bin::Shr, gathered, 28)
            } else {
                self.b.bin_c(Bin::Shr, value, 31)
            };
            let placed = self.b.bin_c(Bin::Shl, bits, place);
            mask = self.b.bin(Bin::Or, mask, placed);
        }
        mask
    }

    /// PINSRW: XMM `dst` の 16 ビットの欄 `index` を `word` の下位 16 ビットにする。
    ///
    /// # 契約
    /// - 前: `index` は 0 から 7 @caller
    /// - 後: 欄 `index` を含む 32 ビットの欄だけを書く @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は 32 ビットの欄の番号の下位 2 ビットと偶奇だけを読むのでどの値でも
    #[flux_rs::spec(fn(&mut Self, RegBits, u8, Value))]
    pub(super) fn insert_word(&mut self, dst: RegBits, index: u8, word: Value) {
        let at = (index >> 1) & 3;
        let old = self.xmm_load(dst, at);
        let (kept, placed) = if index & 1 == 0 {
            (self.b.bin_c(Bin::And, old, 0xFFFF_0000), self.b.bin_c(Bin::And, word, 0xFFFF))
        } else {
            (self.b.bin_c(Bin::And, old, 0xFFFF), self.b.bin_c(Bin::Shl, word, 16))
        };
        let value = self.b.bin(Bin::Or, kept, placed);
        self.xmm_write_from(dst, at, &[value]);
    }
}
