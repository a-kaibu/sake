//! 最適化の段の関数の局所変数の並び。

use super::sketch::{Plans, Sketch};
use super::{ENTRY, FIRST_VALUE, mmx, x87, xmm};
use crate::body::Body;
use crate::head::Head;

/// 関数の宣言する局所変数の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Size {
    /// i32 の局所変数の数 (ENTRY から)。
    i32s: u32,
    /// SSE の浮動小数点の局所変数を持つか。
    pub(super) floats: bool,
    /// XMM の半分の i64 の局所変数の数。
    halves: u32,
    /// XMM と MM レジスタの v128 の局所変数の数。
    vectors: u32,
    /// x87 か MMX の i64 の局所変数の数。
    wides: u32,
    /// x87 の f64 の局所変数の数。
    reals: u32,
}

impl Size {
    /// 命令の列 `code` を、この数の局所変数を宣言する関数一つの module にする。
    ///
    /// # 契約
    /// - 後: 頭 `head` の後に、この数の局所変数と本体 `code` を持つ関数を置いた module
    ///
    /// 篩型で絞らない: 個数はどの値でも (宣言に書くだけ)
    #[flux_rs::spec(fn(Self, &Head, &Body) -> Vec<u8>)]
    pub(super) fn wrap(self, head: &Head, code: &Body) -> Vec<u8> {
        crate::emit::wrap_with(head.bytes(), code, self.i32s, self.floats, (self.halves, self.vectors), (self.wides, self.reals))
    }
}

/// 関数の局所変数の広さ: 種類ごとに、置くブロックが要る数の最大 (領域のブロックは同じ局所変数を使い回す)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Room {
    /// 値の数。
    values: u32,
    /// x87 か MMX の i32 の数。
    ints: u32,
    /// 他の種類の数。
    size: Size,
}

impl Room {
    /// ブロック `sketch` 一つに要る広さ。
    ///
    /// # 契約
    /// - 拒む: 値の数が 32 ビットに収まらなければ `None`
    /// - 後: 見通しの割り当てた局所変数の種類ごとの数 (x87 と MMX は一つのブロックでは片方だけ)
    pub(super) fn of(sketch: &Sketch<'_>) -> Option<Room> {
        let Sketch { block, plans: Plans { xmm, x87, mmx }, .. } = sketch;
        let x87_values = x87::Locals::reals(x87.values, homes(x87));
        let ints = if x87.any { x87::I32_LOCALS.saturating_add(x87.rcs).saturating_add(if x87.form.extended() { x87_values } else { 0 }) } else { u32::from(mmx.any) };
        // 値は、倍精度の形なら f64、80 ビットの形なら i64 と i32 の組。どちらも作業用の i64 の後に並ぶ。
        let (reals, wides) = match (x87.any, x87.form) {
            (false, _) => (0, u32::from(mmx.any)),
            (true, x87::Form::Native(_)) => (x87_values, x87::I64_LOCALS),
            (true, x87::Form::Extended(_)) => (0, x87::I64_LOCALS.saturating_add(x87_values)),
        };
        let floats = block.effects.iter().any(|effect| matches!(effect, sake_ssa::ir::Effect::Float(_)));
        let values = u32::try_from(block.nodes.len()).ok()?;
        Some(Room { values, ints, size: Size { i32s: 0, floats, halves: xmm.count, vectors: xmm.vector_count.saturating_add(mmx.vectors()), wides, reals } })
    }

    /// 二つのブロックが同じ局所変数を使い回せる広さ。
    ///
    /// # 契約
    /// - 後: 種類ごとに大きい方 @test(joined_programs_match_the_reference)
    pub(super) fn with(self, other: Room) -> Room {
        let (a, b) = (self.size, other.size);
        Room {
            values: self.values.max(other.values),
            ints: self.ints.max(other.ints),
            size: Size { i32s: 0, floats: a.floats || b.floats, halves: a.halves.max(b.halves), vectors: a.vectors.max(b.vectors), wides: a.wides.max(b.wides), reals: a.reals.max(b.reals) },
        }
    }

    /// 領域だけが使う i32 の局所変数の初め。
    ///
    /// # 契約
    /// - 後: 入口・値・作業用の局所変数の次の番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn extra(self) -> u32 {
        FIRST_VALUE.saturating_add(self.values).saturating_add(SCRATCH)
    }
}

/// home を持つ x87 の欄。
///
/// # 契約
/// - 後: 入口で読む欄と、周を繰り返すなら周の中で書く欄のビット
///
/// 篩型で絞らない: 欄のビットの集まりはどの値でも
#[flux_rs::spec(fn(&x87::Plan) -> u8)]
const fn homes(x87: &x87::Plan) -> u8 {
    // home を持つのは、入口で読む欄と、周を繰り返すなら周の中で書く欄 (周の終わりに home へ写す) だけ。
    x87.needs.loaded | if x87.loopable { x87.needs.written } else { 0 }
}

/// 作業用の i32 の局所変数の数 (status・entry・loop_a・loop_b・表の先頭・領域の先頭)。
pub(super) const SCRATCH: u32 = 6;

impl xmm::Plan {
    /// 局所変数を置く: 半分の i64 を `halves` から count 個、写しの v128 を `vectors` から vector_count 個。
    ///
    /// # 契約
    /// - 後: 0 からの番号で割り当てた半分に halves を、写しと作業用に vectors を足した見通し @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Self)]
    fn place(mut self, halves: u32, vectors: u32) -> xmm::Plan {
        for slot in self.locals.iter_mut().flatten() {
            *slot = slot.saturating_add(halves);
        }
        for slot in self.vectors.iter_mut().flatten().chain(&mut self.work) {
            *slot = slot.saturating_add(vectors);
        }
        self
    }
}

/// 最適化の段の関数の局所変数の並び (値の i32 の後の、浮動小数点と XMM と x87 か MMX の局所変数)。
pub(super) struct Layout {
    /// 作業用の局所変数の初め ([`SCRATCH`] 個。その後に領域の `extra` 個)。
    pub(super) scratch: u32,
    /// 浮動小数点の局所変数の初め。
    pub(super) floats: u32,
    /// 速い MXCSR の判定の局所変数。
    pub(super) fast_mxcsr: u32,
    /// XMM の半分と写しの局所変数。
    pub(super) xmm: xmm::Plan,
    /// 局所変数を置いた x87 の翻訳の初めの状態。
    pub(super) x87: x87::State,
    /// 局所変数を置いた MMX の翻訳の初めの状態。
    pub(super) mmx: mmx::State,
    /// 関数の宣言する数。
    pub(super) size: Size,
}

impl Layout {
    /// 広さ `room` の局所変数に、見通し `plans` の割り当てを置く (作業用の後に領域の i32 を `extra` 個空ける)。
    ///
    /// # 契約
    /// - 前: `room` は `plans` のブロックに要る広さ以上 @caller
    /// - 後: i32 の局所変数 (値・作業用・領域・速い MXCSR・x87 か MMX の i32) の後に、浮動小数点・XMM の半分と写し・MM レジスタ・x87 か MMX の i64・x87 の f64 の局所変数が重ならずに並ぶ @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(joined_programs_match_the_reference)
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(Room, u32, Plans) -> Layout)]
    pub(super) fn new(room: Room, extra: u32, plans: Plans) -> Layout {
        let Plans { xmm, x87, mmx } = plans;
        let Room { values, ints, size } = room;
        let scratch = FIRST_VALUE.saturating_add(values);
        let int = scratch.saturating_add(SCRATCH).saturating_add(extra).saturating_add(u32::from(size.floats));
        let floats = int.saturating_add(ints);
        let halves = floats.saturating_add(if size.floats { crate::emit::FLOAT_LOCALS.saturating_mul(2) } else { 0 });
        let vectors = halves.saturating_add(size.halves);
        let wide = vectors.saturating_add(size.vectors);
        let real = if x87.form.extended() { wide.saturating_add(x87::I64_LOCALS) } else { wide.saturating_add(size.wides) };
        let locals = x87::Locals::new(int, wide, real, homes(&x87));
        let mmx = mmx.place(vectors.saturating_add(xmm.vector_count), wide, int);
        Layout { scratch, floats, fast_mxcsr: int.saturating_sub(1), xmm: xmm.place(halves, vectors), x87: x87::State::new(x87, locals), mmx: mmx::State::new(mmx), size: Size { i32s: floats.saturating_sub(ENTRY), ..size } }
    }
}
