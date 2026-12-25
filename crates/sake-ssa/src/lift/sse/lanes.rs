//! SSE2 の欄の移動・並べ替え・バイト単位のシフトの持ち上げ (欄ごとの整数の演算と 8・16 ビットの欄の並べ替えは
//! [`crate::ir::Float::Vector`]、ビット単位のシフトは [`crate::ir::Float::Shift`])。どれも XMM の 32 ビットの欄の読み書きと
//! 32 ビットの値の演算だけで表す (新しい作用は要らない)。
//!
//! 読み出しは全て書き込みより先に置き、書くのは値が変わりうる欄だけにする: 64 ビットの半分を丸ごと移す形
//! (UNPCKLPD・MOVLPD・SHUFPD など) は、最適化の段が半分の局所変数の写し一つにする。

use alloc::vec::Vec;

use sake_cpu::RegBits;
use sake_cpu::inst::sse::{Half, Lane, Shuffle, Xmm};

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
            }
            Half::StoreLow | Half::StoreHigh => {
                let Xmm::Mem(mem) = other else { return false };
                let first = if half == Half::StoreHigh { 2 } else { 0 };
                let lanes = [self.xmm_load(xmm, first), self.xmm_load(xmm, first | 1)];
                self.put_mem(mem, &lanes, false);
            }
        }
        true
    }

    /// UNPCKL*・PUNPCKLDQ・PUNPCKLQDQ (`first` が 0) と UNPCKH*・PUNPCKHDQ・PUNPCKHQDQ (`first` が 2): `dst` と `src` の欄 `first`
    /// からの 64 ビットを、32 ビット (`quads` なら 64 ビット) の欄ごとに交互に並べる。
    ///
    /// # 契約
    /// - 前: `first` は 0 か 2 @caller
    /// - 後: `dst` を交互に並べた値にする (64 ビットの下半分では、変わらない `dst` の下位の半分を書かない) @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は下位 2 ビットだけを読むのでどの値でも
    #[flux_rs::spec(fn(&mut Self, bool, u8, RegBits, Xmm))]
    pub(super) fn unpack(&mut self, quads: bool, first: u8, dst: RegBits, src: Xmm) {
        let source = self.sse_source(src, Span::Sixteen, true);
        if quads && first == 0 {
            let lanes = [self.source_lane(source, 0), self.source_lane(source, 1)];
            self.xmm_write_from(dst, 2, &lanes);
            return;
        }
        let a = [self.xmm_load(dst, first), self.xmm_load(dst, first | 1)];
        let b = [self.source_lane(source, first), self.source_lane(source, first | 1)];
        let ([a0, a1], [b0, b1]) = (a, b);
        let lanes = if quads { [a0, a1, b0, b1] } else { [a0, b0, a1, b1] };
        self.xmm_write(dst, &lanes);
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
