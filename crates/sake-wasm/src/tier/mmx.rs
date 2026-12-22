//! 最適化の段の MMX: MM レジスタを v128 の局所変数に置いて、Wasm の SIMD の命令で計算する。
//!
//! - MM レジスタは x87 の物理的なレジスタの仮数で、番号は TOP によらない。局所変数の下位 64 ビットが MM の値で、上位 64 ビットは
//!   決めない (どの計算も、結果の下位 64 ビットはオペランドの下位 64 ビットだけで決まる形にする)。
//! - 入口で、待っている隠していない例外が無いことと、書く前に読む MM の仮数が記憶にそのまま置いてあること (ホストが倍精度のビットで
//!   置いた x87 の値 [`abi::X87_F64`] でないこと) を確かめる。成り立たなければ、周の最初の MMX の命令の前で参照実行器へ抜ける。
//!   どちらもブロックの中では変わらない (MMX の命令は状態語も制御語も変えず、x87 の命令は同じブロックに無い)。
//! - 抜けるときは、書いた MM の仮数と、全て 1 の符号・指数を書き、TOP を 0 に、空きの印を最後の命令の形 (EMMS なら全て空き、
//!   他は全て空きでない) にする。命令を一つも終えていなければ何も書かない (x87 のレジスタの指数も空きの印も入口のまま)。
//! - 周を繰り返すときは局所変数のまま次の周へ持ち越す。まだ書いていない周の途中で抜けるときは、前の周を終えていれば
//!   (実行した命令の数 [`DONE`] が 0 でなければ) 前の周が書いた MM も書く。

use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Bits, Int, Way};
use sake_ssa::ir::{Block, Effect, Step};
use wasm_encoder::{BlockType, Instruction};

use super::{DONE, Tier};
use crate::abi::{self, Code};
use crate::emit::at;

/// MM の集まり (ビット i が MM`i`)。
type Set = u8;

/// ブロックの MMX の見通しと局所変数 (翻訳の前に一度、作用を順に見て作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    /// 書く前に読む MM (入口で記憶から読む)。
    read: Set,
    /// 書く MM。
    written: Set,
    /// 周の終わりの空きの印 (MMX の命令が無ければ `None`)。
    end: Option<Tags>,
    /// 入口の確かめの結果の i32 の局所変数。
    ok: u32,
    /// MM ごとの v128 の局所変数 (触れる MM だけ)。
    locals: [Option<u32>; 8],
    /// 作業用の v128 の局所変数。
    work: u32,
    /// v128 の局所変数の数 (MM と作業用)。
    pub(super) count: u32,
}

/// MMX の命令の後の空きの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tags {
    /// 全て空きでない (EMMS の他の命令)。
    Valid,
    /// 全て空き (EMMS)。
    Empty,
}

/// 翻訳の途中の状態。
#[derive(Clone, Copy, Debug)]
pub(super) struct State {
    /// ブロックの見通し。
    plan: Plan,
    /// 周の中でここまでに書いた MM。
    written: Set,
    /// 周の中の最後の MMX の命令の後の空きの印 (まだ無ければ `None`: 周の入口のまま)。
    tags: Option<Tags>,
    /// 周の中で入口の確かめを済ませたか。
    checked: bool,
}

impl State {
    /// # 契約
    /// - 後: 周の入口の状態
    pub(super) const fn new(plan: Plan) -> State {
        State { plan, written: 0, tags: None, checked: false }
    }
}

/// 同じ MM どうしの、値によらず結果の決まる計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fixed {
    /// 全てのビットが 0。
    Zeros,
    /// 全てのビットが 1。
    Ones,
}

/// 命令 `op` が同じ MM どうしの、値によらず結果の決まる計算なら、その結果 (レジスタを 0 か全て 1 にする決まった書き方)。
///
/// # 契約
/// - 拒む: 二つのオペランドが違うか、結果が値で決まるなら `None`
/// - 後: PXOR・PANDN・PSUB・PSUBS・PSUBUS・PCMPGT なら 0、PCMPEQ なら全て 1 @test(mmx_registers_cleared_by_themselves_are_not_read)
pub(super) fn fixed(op: Mmx) -> Option<Fixed> {
    match op {
        Mmx::Bits { op: Bits::Xor | Bits::AndNot, dst, src: Mm::Reg(src) }
        | Mmx::Int { op: Int::Sub | Int::SubSigned | Int::SubUnsigned | Int::Greater, dst, src: Mm::Reg(src), .. } => (dst & 7 == src & 7).then_some(Fixed::Zeros),
        Mmx::Int { op: Int::Equal, dst, src: Mm::Reg(src), .. } => (dst & 7 == src & 7).then_some(Fixed::Ones),
        Mmx::Bits { .. }
        | Mmx::Int { .. }
        | Mmx::MoveToMm { .. }
        | Mmx::MoveFromMm { .. }
        | Mmx::Move { .. }
        | Mmx::Mix { .. }
        | Mmx::Shift { .. }
        | Mmx::Shuffle { .. }
        | Mmx::MoveMask { .. }
        | Mmx::ExtractWord { .. }
        | Mmx::InsertWord { .. }
        | Mmx::MaskedStore { .. }
        | Mmx::ToXmm { .. }
        | Mmx::FromXmm { .. }
        | Mmx::FromInts { .. }
        | Mmx::ToInts { .. }
        | Mmx::Empty => None,
    }
}

/// # 契約
/// - 後: MM`mm` だけの集まり
///
/// 篩型で絞らない: 番号は 8 を法として扱う (& 7 で絞る)
#[flux_rs::spec(fn(u8) -> Set)]
const fn bit(mm: u8) -> Set {
    1u8 << (mm & 7)
}

/// 命令 `op` が読む MM と書く MM。
///
/// # 契約
/// - 後: (読む MM の集まり、書く MM の集まり)。同じ MM どうしの結果の決まる計算 ([`fixed`]) は読まない @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
///
/// 篩型で絞らない: 集まりはビットの並び
#[flux_rs::spec(fn(Mmx) -> (Set, Set))]
fn uses(op: Mmx) -> (Set, Set) {
    let of = |mm: Mm| match mm {
        Mm::Reg(reg) => bit(reg),
        Mm::Mem(_) => 0,
    };
    if fixed(op).is_some() {
        return match op {
            Mmx::Bits { dst, .. } | Mmx::Int { dst, .. } => (0, bit(dst)),
            Mmx::MoveToMm { .. } | Mmx::MoveFromMm { .. } | Mmx::Move { .. } | Mmx::Mix { .. } | Mmx::Shift { .. } | Mmx::Shuffle { .. } | Mmx::MoveMask { .. } | Mmx::ExtractWord { .. } | Mmx::InsertWord { .. } | Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. } | Mmx::Empty => (0, 0),
        };
    }
    match op {
        Mmx::MoveToMm { mm, .. } | Mmx::FromXmm { mm, .. } => (0, bit(mm)),
        Mmx::MoveFromMm { mm, .. } | Mmx::ToXmm { mm, .. } => (bit(mm), 0),
        Mmx::Move { way: Way::Load, mm, other } => (of(other), bit(mm)),
        Mmx::Move { way: Way::Store, mm, other } => (bit(mm), of(other)),
        Mmx::Int { dst, src, .. } | Mmx::Bits { dst, src, .. } | Mmx::Mix { dst, src, .. } => (bit(dst) | of(src), bit(dst)),
        Mmx::Shift { dst, count, .. } => match count {
            MmCount::Imm(_) => (bit(dst), bit(dst)),
            MmCount::Mm(src) => (bit(dst) | of(src), bit(dst)),
        },
        Mmx::Shuffle { dst, src, .. } => (of(src), bit(dst)),
        Mmx::MoveMask { src, .. } | Mmx::ExtractWord { src, .. } => (bit(src), 0),
        Mmx::InsertWord { dst, .. } => (bit(dst), bit(dst)),
        Mmx::MaskedStore { src, mask, .. } => (bit(src) | bit(mask), 0),
        Mmx::FromInts { src, .. } => (of(src), 0),
        Mmx::ToInts { dst, .. } => (0, bit(dst)),
        Mmx::Empty => (0, 0),
    }
}

/// ブロック `block` に MMX の命令があるか。
///
/// # 契約
/// - 後: MMX の作用があれば真
pub(super) fn used(block: &Block) -> bool {
    block.effects.iter().any(|effect| matches!(effect, Effect::Mmx(_)))
}

/// 命令 `op` の後の空きの印。
///
/// # 契約
/// - 後: EMMS なら Empty、他は Valid
const fn tags(op: Mmx) -> Tags {
    if matches!(op, Mmx::Empty) { Tags::Empty } else { Tags::Valid }
}

/// ブロック `block` の MMX の見通し。局所変数は、入口の確かめの i32 を `ok` に、v128 を `first` から並べる。
///
/// # 契約
/// - 後: 書く前に読む MM・書く MM・周の終わりの空きの印と、触れる MM と作業用の v128 の局所変数。MMX の命令が無ければ局所変数は 0 個 @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
///
/// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
#[flux_rs::spec(fn(&Block, u32, u32) -> Plan)]
pub(super) fn plan(block: &Block, ok: u32, first: u32) -> Plan {
    let mut plan = Plan { read: 0, written: 0, end: None, ok, locals: [None; 8], work: first, count: 0 };
    for effect in &block.effects {
        let Effect::Mmx(step) = *effect else { continue };
        let op = step.op.get();
        let (read, written) = uses(op);
        plan.read |= read & !plan.written;
        plan.written |= written;
        plan.end = Some(tags(op));
    }
    if plan.end.is_none() {
        return plan;
    }
    plan.count = 1;
    for (mm, slot) in (0u8..).zip(&mut plan.locals) {
        if (plan.read | plan.written) & bit(mm) != 0 {
            *slot = Some(first.saturating_add(plan.count));
            plan.count = plan.count.saturating_add(1);
        }
    }
    plan
}

/// MM`mm` の状態の記憶の位置 (物理的なレジスタ R`mm`)。
///
/// # 契約
/// - 後: x87 の部分の初めから 16 × mm
///
/// 篩型で絞らない: 位置は番号の一次式 (& 7 で絞る)
#[flux_rs::spec(fn(u8) -> u32)]
fn offset(mm: u8) -> u32 {
    abi::X87.saturating_add(u32::from(mm & 7).saturating_mul(16))
}

impl Tier<'_> {
    /// MM`mm` の局所変数。
    ///
    /// # 契約
    /// - 前: ブロックが MM`mm` に触れる @caller
    /// - 後: v128 の局所変数の番号 (割り当てが無ければ u32::MAX: 検証が module を拒む)
    ///
    /// 篩型で絞らない: 番号はどの値でも (割り当てを引くだけ)
    #[flux_rs::spec(fn(&Self, u8) -> u32)]
    pub(super) fn mm_local(&self, mm: u8) -> u32 {
        self.mmx.plan.locals.get(usize::from(mm & 7)).copied().flatten().unwrap_or(u32::MAX)
    }

    /// 作業用の v128 の局所変数。
    ///
    /// # 契約
    /// - 後: 作業用の局所変数の番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (割り当てを引くだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn mm_work(&self) -> u32 {
        self.mmx.plan.work
    }

    /// 入口: 前提を確かめ (結果を ok に置く)、書く前に読む MM の仮数を局所変数へ読む。
    ///
    /// # 契約
    /// - 後: MMX の命令があれば、ok を「待っている隠していない例外が無く、書く前に読む MM が倍精度で置いてない」にし、書く前に読む MM を局所変数へ読む命令を足す。無ければ何も足さない @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(super) fn mmx_entry(&mut self) {
        let plan = self.mmx.plan;
        if plan.end.is_none() {
            return;
        }
        // 状態語 & !制御語 の例外のビット。
        self.konst(0);
        self.op(Instruction::I32Load(at(abi::X87_STATUS, 2)));
        self.konst(0);
        self.op(Instruction::I32Load(at(abi::X87_CONTROL, 2)));
        self.konst(u32::MAX);
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.konst(0x3F);
        self.op(Instruction::I32And);
        if plan.read != 0 {
            self.konst(0);
            self.op(Instruction::I32Load(at(abi::X87_F64, 2)));
            self.konst(u32::from(plan.read));
            self.op(Instruction::I32And);
            self.op(Instruction::I32Or);
        }
        self.op(Instruction::I32Eqz);
        self.op(Instruction::LocalSet(plan.ok));
        for mm in 0u8..8 {
            if plan.read & bit(mm) != 0 {
                self.konst(0);
                self.op(Instruction::V128Load64Zero(at(offset(mm), 3)));
                self.op(Instruction::LocalSet(self.mm_local(mm)));
            }
        }
    }

    /// 周の中の最初の MMX の命令の前で、入口の確かめが成り立たなければ命令の前の状態で抜ける。
    ///
    /// # 契約
    /// - 後: 周の中で最初なら ok が 0 のとき `before` で Interpret で抜ける命令を足す。二つ目からは何も足さない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32) -> ())]
    pub(super) fn mmx_enter(&mut self, before: Option<Step>, step: u32) {
        if self.mmx.checked {
            return;
        }
        self.mmx.checked = true;
        self.op(Instruction::LocalGet(self.mmx.plan.ok));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }

    /// 命令 `op` を終えたと記す (以後の抜け道が、書いた MM と空きの印を書く)。
    ///
    /// # 契約
    /// - 後: 書いた MM と空きの印を命令の後にする
    /// - 変える: self.mmx
    pub(super) fn mmx_done(&mut self, op: Mmx) {
        self.mmx.written |= uses(op).1;
        self.mmx.tags = Some(tags(op));
    }

    /// 抜けるときに MM と空きの印と TOP を記憶へ書く。`step` が `None` (周の入口) なら、前の周の終わりの状態を、周を一度でも
    /// 終えたときだけ書く。
    ///
    /// # 契約
    /// - 後: 今の位置 (周の入口なら前の周の終わり) までに MMX の命令を終えていれば、書いた MM・空きの印・TOP を記憶へ書く命令を足す。終えていなければ何も書かない @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(super) fn mmx_flush(&mut self, step: Option<Step>) {
        let State { plan, written, tags, checked: _ } = self.mmx;
        let Some(end) = plan.end else { return };
        let (written, tags) = if step.is_some() { (written, tags) } else { (0, None) };
        self.mmx_store(written);
        if let Some(tags) = tags {
            self.mmx_store_tags(tags);
        }
        // 周の中でまだ書いていない MM と空きの印は、前の周を終えていれば前の周の終わりの値。
        let carried = plan.written & !written;
        if self.loops && (carried != 0 || tags.is_none()) {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            self.mmx_store(carried);
            if tags.is_none() {
                self.mmx_store_tags(end);
            }
            self.op(Instruction::End);
        }
    }

    /// 集まり `set` の MM を物理的なレジスタへ書く (仮数と、全て 1 の符号・指数)。
    ///
    /// # 契約
    /// - 後: set の MM ごとに仮数と符号・指数 0xFFFF を書き、倍精度の印 ([`abi::X87_F64`]) のビットを下ろす命令を足す (空なら何も足さない)
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 集まりはビットの並び
    #[flux_rs::spec(fn(&mut Self, Set) -> ())]
    fn mmx_store(&mut self, set: Set) {
        if set == 0 {
            return;
        }
        for mm in 0u8..8 {
            if set & bit(mm) != 0 {
                // 16 バイトの項目 = 仮数 8 バイト、符号・指数 2 バイト、使わない 6 バイト。
                self.konst(0);
                self.op(Instruction::LocalGet(self.mm_local(mm)));
                self.op(Instruction::I64Const(0xFFFF));
                self.op(Instruction::I64x2ReplaceLane(1));
                self.op(Instruction::V128Store(at(offset(mm), 4)));
            }
        }
        self.konst(0);
        self.konst(0);
        self.op(Instruction::I32Load(at(abi::X87_F64, 2)));
        self.konst(!u32::from(set));
        self.op(Instruction::I32And);
        self.op(Instruction::I32Store(at(abi::X87_F64, 2)));
    }

    /// TOP を 0 に、空きの印を `tags` にする。
    ///
    /// # 契約
    /// - 後: TOP と空きの印を書く命令を足す
    /// - 変える: self.code
    fn mmx_store_tags(&mut self, tags: Tags) {
        self.mmx_clear_top();
        self.konst(0);
        self.konst(match tags {
            Tags::Valid => 0,
            Tags::Empty => 0xFF,
        });
        self.op(Instruction::I32Store(at(abi::X87_EMPTY, 2)));
    }

    /// TOP を 0 にする (メモリへ書けなかった MMX の命令も TOP を 0 にする。空きの印は変えない)。
    ///
    /// # 契約
    /// - 後: TOP に 0 を書く命令を足す
    /// - 変える: self.code
    pub(super) fn mmx_clear_top(&mut self) {
        self.konst(0);
        self.konst(0);
        self.op(Instruction::I32Store(at(abi::X87_TOP, 2)));
    }
}
