//! 最適化の段の x87: x87 のレジスタを f64 の局所変数に置いて、Wasm の f64 の命令で計算する。
//!
//! - スタックの形 (TOP の動き、どの欄が埋まっているか) は、ブロックの中では命令から決まる。周の入口の TOP からの位置
//!   (相対の欄) ごとに、周の中で分かっていること ([`Track`]) を翻訳のときに追い、ST(i) を読む・積む・下ろすことは局所変数の
//!   付け替えにする (FLD ST(i)・FXCH・FST ST(i) は命令を作らない)。
//! - 入口で、ブロックが前提にする形 (読む欄が埋まり、積む先が空き) と、読む欄の値が倍精度で正確に表せること (0 か、
//!   指数が倍精度の正規化数の範囲で仮数の下位 11 ビットが 0)、PM を隠していて待っている例外が無いことを確かめる
//!   ([`flush`] の入口)。成り立たなければ、周の最初の x87 の命令の前で参照実行器へ抜ける。
//! - 計算は、精度がブロックの形 ([`Form::Native`]) の 53 ビットか 24 ビットで最も近い値への丸めで、PE が既に立っているときだけ ([`Locals::arith_ok`])。結果が
//!   正規化数 (最小の正規化数より大きい) か正確な 0 でなければ命令の前で抜ける (倍精度と 53 ビットの精度の 80 ビットの
//!   丸めが一致する範囲)。C1 (切り上げたか) は計算せず、演算と値を残し、ホストが作る ([`sake_cpu::fpu::LazyC1`])。
//! - スタックの誤り (空きを読む、埋まった所へ積む) は翻訳のときに分かるので、その命令の前で必ず抜ける。
//! - 抜けるときは、周の中で書いた欄を 80 ビットの形で状態の記憶へ書き、空きの印・TOP・状態語・C1・FIP・制御語を書く。
//! - 周を繰り返すのは、周の終わりのスタックの形が入口と同じときだけ ([`Plan::loopable`])。周をまたぐ値は欄ごとの
//!   局所変数 (home) に写す。

mod flush;
mod locals;

pub(super) use self::flush::State;
pub(super) use self::locals::{I32_LOCALS, I64_LOCALS, Locals};

use sake_cpu::fpu::LazyC1;
use sake_cpu::f80::Function;
use sake_cpu::ieee::Size;
use sake_cpu::inst::x87::{Operand, Real, Unary, X87};
use sake_ssa::ir::{Block, Effect, Moves, Unit};

/// レジスタの値の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// f64 の局所変数。制御語の精度がこの大きさ (倍精度は 53 ビット、単精度は 24 ビット) のときだけ計算する。
    Native(Size),
    /// 80 ビットの値: 仮数の i64 と、符号・指数の i32 の局所変数の組 ([`Locals::exponent`])。丸めの要る計算は `env.float`
    /// (この番号の関数) に任せる。
    Extended(u32),
}

impl Form {
    /// # 契約
    /// - 後: 頭 `head` が `env.float` を import するなら Extended、しなければ精度 `native` の Native
    pub(super) const fn of(head: &crate::head::Head, native: Size) -> Form {
        match head.float() {
            Some(float) => Form::Extended(float),
            None => Form::Native(native),
        }
    }

    /// # 契約
    /// - 後: 80 ビットの形か
    pub(super) const fn extended(self) -> bool {
        matches!(self, Form::Extended(_))
    }
}

/// 相対の欄の埋まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fill {
    /// 周の中でまだ触れていない (周の入口の形のまま)。
    Entry,
    /// 埋まっている。
    Full,
    /// 空き。
    Empty,
}

/// 遅延した C1 の二つ目の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Second {
    /// f64 の局所変数 (ビットを書く)。
    Value(u32),
    /// 丸めの方向 RC を置いた i32 の局所変数。
    Rc(u32),
    /// 定数。
    Fixed(u32),
}

/// C1 の分かっていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum C1 {
    /// 周の中でまだ変えていない (C1 の局所変数 [`Locals::kind`] などのまま)。
    Entry,
    /// 0。
    Zero,
    /// 演算 `op` を f64 の局所変数 `a` と `b` に施した丸めが切り上げたか。
    Lazy {
        /// 演算。
        op: LazyC1,
        /// 一つ目の値の f64 の局所変数。
        a: u32,
        /// 二つ目の値。
        b: Second,
    },
}

/// # 契約
/// - 後: 相手 `operand` がメモリなら 1、ST(i) なら 0
///
/// 篩型で絞らない: 答えは 0 か 1 の定数
#[flux_rs::spec(fn(Operand) -> u32)]
const fn memory(operand: Operand) -> u32 {
    match operand {
        Operand::St(_) => 0,
        Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => 1,
    }
}

/// 入口で確かめる形と、周の中で書く欄。ビット s が相対の欄 s。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Needs {
    /// 入口で埋まっている欄。
    pub(super) full: u8,
    /// 入口で空きの欄。
    pub(super) empty: u8,
    /// 入口の値を読む欄 (倍精度で正確に表せることも確かめて局所変数へ読む)。
    pub(super) loaded: u8,
    /// 書く欄 (積む先を含む)。
    pub(super) written: u8,
}

/// # 契約
/// - 後: 相対の欄 `slot` のビット
///
/// 篩型で絞らない: 欄は 8 を法として扱う (& 7 で絞る)
#[flux_rs::spec(fn(usize) -> u8)]
const fn bit(slot: usize) -> u8 {
    1u8 << (slot & 7)
}

/// 周の中の位置の、x87 の状態の分かっていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Track {
    /// TOP − 周の入口の TOP (8 を法として)。
    pub(super) off: u8,
    /// 相対の欄ごとの埋まり方。
    pub(super) fill: [Fill; 8],
    /// 相対の欄ごとに、周の中で書いた値の f64 の局所変数 (`None` なら周の入口の値: 欄の home の局所変数)。
    pub(super) value: [Option<u32>; 8],
    /// C1。
    pub(super) c1: C1,
    /// FIP (`None` なら周の入口の値: 局所変数 [`Locals::ip`])。
    pub(super) ip: Option<u32>,
    /// 前の命令で必ず抜けた (後の命令は作らない)。
    pub(super) dead: bool,
}

impl Track {
    /// 周の入口。
    pub(super) const START: Track = Track { off: 0, fill: [Fill::Entry; 8], value: [None; 8], c1: C1::Entry, ip: None, dead: false };

    /// ST(`i`) の相対の欄。
    ///
    /// # 契約
    /// - 後: (off + i) mod 8
    ///
    /// 篩型で絞らない: 欄は 8 を法として扱う (& 7 で絞る)
    #[flux_rs::spec(fn(&Self, u8) -> usize)]
    pub(super) fn slot(&self, i: u8) -> usize {
        usize::from(self.off.wrapping_add(i) & 7)
    }

    /// 命令のスタックの動き `moves` を施す。入口の形への前提を `needs` に足す (`loops` なら、読まずに書く入口の欄も
    /// 埋まっていることを前提にする: 周の終わりの形を入口と比べられるように)。
    ///
    /// # 契約
    /// - 拒む: 空きの欄を読むか、埋まった欄へ積むなら偽 (スタックの誤り。`self` は途中まで変わる)
    /// - 後: 読む欄・積む先・書く欄・下ろす欄の埋まり方と off を命令の後にし、入口の形への前提を needs に足して真 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.fill, self.off, needs
    pub(super) fn apply(&mut self, moves: Moves, loops: bool, needs: &mut Needs) -> bool {
        for i in moves.reads.into_iter().flatten() {
            let slot = self.slot(i);
            if !self.read(slot, needs) {
                return false;
            }
        }
        if moves.push {
            self.off = self.off.wrapping_add(7) & 7;
            let slot = self.slot(0);
            needs.written |= bit(slot);
            match self.fill.get(slot).copied() {
                Some(Fill::Entry) => needs.empty |= bit(slot),
                Some(Fill::Empty) => {}
                Some(Fill::Full) | None => return false,
            }
            self.set(slot, Fill::Full);
        }
        for i in moves.writes.into_iter().flatten() {
            let slot = self.slot(i);
            needs.written |= bit(slot);
            if loops && self.fill.get(slot) == Some(&Fill::Entry) {
                needs.full |= bit(slot);
            }
            self.set(slot, Fill::Full);
        }
        for _ in 0..moves.pops {
            let slot = self.slot(0);
            if !self.read(slot, needs) {
                return false;
            }
            self.set(slot, Fill::Empty);
            self.off = self.off.wrapping_add(1) & 7;
        }
        true
    }

    /// 相対の欄 `slot` を読む (入口のままなら、入口で埋まって値を読むことを前提にする)。
    ///
    /// # 契約
    /// - 拒む: 空きなら偽
    /// - 後: 入口のままなら needs.full・loaded に足して埋まっている、とする
    /// - 変える: self.fill, needs
    ///
    /// 篩型で絞らない: 欄の番号はどの値でも (配列の get で読む)
    #[flux_rs::spec(fn(&mut Self, usize, &mut Needs) -> bool)]
    fn read(&mut self, slot: usize, needs: &mut Needs) -> bool {
        match self.fill.get(slot).copied() {
            Some(Fill::Entry) => {
                needs.full |= bit(slot);
                needs.loaded |= bit(slot);
                self.set(slot, Fill::Full);
                true
            }
            Some(Fill::Full) => true,
            Some(Fill::Empty) | None => false,
        }
    }

    /// # 契約
    /// - 後: 相対の欄 `slot` の埋まり方を `fill` にする
    /// - 変える: self.fill
    ///
    /// 篩型で絞らない: 欄の番号はどの値でも (配列の get_mut で書く)
    #[flux_rs::spec(fn(&mut Self, usize, Fill) -> ())]
    fn set(&mut self, slot: usize, fill: Fill) {
        if let Some(at) = self.fill.get_mut(slot) {
            *at = fill;
        }
    }
}

/// 命令が C1 をどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SetsC1 {
    /// 変えない。
    Kept,
    /// 0 にする。
    Zero,
    /// 計算が決める: 丸めが切り上げたか (倍精度の形では遅延する)、余りの商のビット、FXAM の符号。
    Rounded,
}

/// # 契約
/// - 後: 速い経路の命令 `op` (スタックの誤りも隠していない例外も無い) が C1 をどうするか: FCOMI の形・FCMOVcc・状態語と制御語の命令・FWAIT・FNOP は変えない。丸める命令 (四則・平方根・FRNDINT・FST m32・FIST・三角関数・対数・べき乗・FSCALE) は切り上げたか (倍精度の形の FST m64 は正確なので 0)、余りは商のビット、FXAM は符号。他は 0 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
pub(super) const fn sets_c1(op: X87) -> SetsC1 {
    match op {
        X87::Examine | X87::Trig(_) | X87::Math(_) | X87::Scale | X87::Remainder { .. } | X87::Arith { .. } | X87::ArithTo { .. } | X87::Unary(Unary::Sqrt | Unary::Round) | X87::Store { dst: Operand::Real(_, Real::F32) | Operand::Int(..), .. } => SetsC1::Rounded,
        X87::Load(_)
        | X87::Constant(_)
        | X87::Store { .. }
        | X87::StorePopQuiet(_)
        | X87::Compare { .. }
        | X87::Test
        | X87::Unary(Unary::Negate | Unary::Abs)
        | X87::Exchange(_)
        | X87::Extract
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop => SetsC1::Zero,
        X87::CompareFlags { .. }
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::Wait
        | X87::Nop
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Legacy => SetsC1::Kept,
    }
}

/// 命令が作る新しい値の局所変数の数 (f64、丸めの方向を置く i32)。
///
/// # 契約
/// - 後: 速い経路の命令 `op` が使う新しい f64 の局所変数 (積む値・結果・メモリの相手・FIST の丸めた値) と i32 の局所変数 (FIST・FRNDINT の RC) の数
///
/// 篩型で絞らない: 局所変数の数は形ごとの定数
#[flux_rs::spec(fn(X87) -> (u32, u32))]
pub(super) const fn fresh(op: X87) -> (u32, u32) {
    match op {
        X87::Load(Operand::St(_))
        | X87::StorePopQuiet(_)
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Exchange(_)
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::Wait
        | X87::Nop
        | X87::Examine
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Legacy => (0, 0),
        X87::Trig(Function::SinCos | Function::Tan) | X87::Extract => (2, 0),
        X87::Trig(Function::Sin | Function::Cos) | X87::Math(_) | X87::Scale | X87::Remainder { .. } | X87::Load(_) | X87::Constant(_) | X87::ArithTo { .. } | X87::MoveIf { .. } | X87::Unary(Unary::Negate | Unary::Abs | Unary::Sqrt) | X87::Store { dst: Operand::Int(..), truncate: true, .. } => (1, 0),
        X87::Unary(Unary::Round) | X87::Store { dst: Operand::Int(..), truncate: false, .. } => (1, 1),
        X87::Arith { op: _, src } => (memory(src).saturating_add(1), 0),
        X87::Compare { src, .. } => (memory(src), 0),
        X87::Store { .. } => (0, 0),
    }
}

/// 80 ビットの形で、命令が作る新しい値の組の数。
///
/// # 契約
/// - 後: 命令 `op` が使う新しい値の組の数: [`fresh`] と同じで、整数へ書く命令 (整数は作業用の局所変数で受ける) だけ 0
///
/// 篩型で絞らない: 局所変数の数は形ごとの定数
#[flux_rs::spec(fn(X87) -> u32)]
const fn fresh_extended(op: X87) -> u32 {
    if matches!(op, X87::Store { .. }) { 0 } else { fresh(op).0 }
}

/// ブロックの x87 の見通し (翻訳の前に一度、作用を順に見て作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    /// 値の持ち方。
    pub(super) form: Form,
    /// x87 の作用があるか (無ければ何も作らない)。
    pub(super) any: bool,
    /// 入口の形の前提と触れる欄。
    pub(super) needs: Needs,
    /// 周を繰り返してよいか (周の終わりの TOP が入口と同じで (埋まり方も同じになる)、スタックの誤りで必ず抜けることが無い)。
    pub(super) loopable: bool,
    /// 周の終わりの状態。
    pub(super) end: Track,
    /// 新しい f64 の局所変数の数。
    pub(super) values: u32,
    /// RC を置く i32 の局所変数の数。
    pub(super) rcs: u32,
    /// 状態語の条件の符号か C1 を変えるか。
    pub(super) status: bool,
    /// FIP を変えるか。
    pub(super) ip: bool,
    /// 制御語を変えるか (FLDCW)。
    pub(super) control: bool,
}

/// ブロック `block` の x87 の見通し (`loops` は周を繰り返しうるか、`mmx` は MMX の命令を持つブロックか)。
///
/// # 契約
/// - 後: 作用を順に Track::apply で追った入口の形の前提・書く欄・周の終わりの状態・局所変数の数。スタックの誤りか遅延した C1 の FNSTSW で必ず抜ける命令の後は見ない。周を繰り返せるのは、loops で、必ず抜けず、終わりの off が 0 のとき @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
pub(super) fn plan(block: &Block, loops: bool, mmx: bool, form: Form) -> Plan {
    let mut plan = Plan { form, any: false, needs: Needs::default(), loopable: true, end: Track::START, values: 0, rcs: 0, status: false, ip: false, control: false };
    // C1 が丸めた命令に遅延しているか (周の入口では状態の記憶の番号で、FNSTSW は番号を見て抜ける)。
    let mut lazy_c1 = false;
    for effect in &block.effects {
        // 待つ確かめだけは、MMX の命令のないブロックなら x87 の入口の確かめが受け持つ。
        let Effect::X87(step) = *effect else {
            plan.any |= matches!(effect, Effect::X87Wait) && !mmx;
            continue;
        };
        let Unit::X87(lifted) = step.op else { continue };
        plan.any = true;
        if plan.end.dead {
            continue;
        }
        let op = lifted.get();
        // 80 ビットの値になる命令は、倍精度の形では必ず抜ける。
        if lifted.wide() && !form.extended() {
            plan.end.dead = true;
            plan.loopable = false;
            continue;
        }
        // FNSTSW は、C1 が前の命令の丸めに遅延していれば必ず抜ける (calc.rs の x87_status_word)。
        if !plan.end.apply(lifted.moves(), loops, &mut plan.needs) || (lazy_c1 && matches!(op, X87::StoreStatus(_))) {
            plan.end.dead = true;
            plan.loopable = false;
            continue;
        }
        let (values, rcs) = if form.extended() { (fresh_extended(op), 0) } else { fresh(op) };
        plan.values = plan.values.saturating_add(values);
        plan.rcs = plan.rcs.saturating_add(rcs);
        match sets_c1(op) {
            SetsC1::Kept => {}
            SetsC1::Zero => {
                plan.status = true;
                lazy_c1 = false;
            }
            SetsC1::Rounded => {
                plan.status = true;
                lazy_c1 = !form.extended();
            }
        }
        plan.status |= matches!(op, X87::Compare { .. } | X87::Test | X87::ClearExceptions);
        if !op.control() {
            plan.end.ip = Some(step.at);
            plan.ip = true;
        }
        plan.control |= matches!(op, X87::LoadControl(_));
    }
    // 終わりの off が 0 なら、埋まり方は入口の前提と同じ: off は積むと −1、下ろすと +1 しか動かず、積む先は空き・
    // 下ろす欄は埋まりと確かめるので、off が欄 s の境を最後に越えた向き (積む・下ろす) が s の埋まりと入口の前提の
    // 両方を決める。書く欄は入口のままなら埋まりを前提にし (loops)、空きなら積むときに誤りで止まる。
    plan.loopable = plan.loopable && loops && plan.end.off == 0;
    plan
}
