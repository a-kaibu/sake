//! 最適化の段の x87 の入口と抜け道: 状態の記憶の x87 の部分 ([`abi::X87`]) と局所変数の行き来。
//!
//! 倍精度の形では、レジスタの値は倍精度のまま行き来する: 入口は [`abi::X87_F64`] のビットが立つ (ホストが倍精度に正確に収まる値を倍精度で置いた)
//! ことを確かめて倍精度のビットを読み、抜け道は倍精度のビットを書いてビットを立てる。80 ビットの形との変換はホスト
//! ([`abi::encode_x87`]・[`abi::decode_x87`]) だけが行う。80 ビットの形では、入口は倍精度で置いてある欄をその場で 80 ビットの形に
//! して読み、抜け道は 80 ビットの形を書いてビットを下ろす。

use sake_cpu::fpu::{C1 as C1_BIT, LazyC1};
use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use super::{C1, Locals, Plan, Track};
use crate::abi::Code;
use crate::emit::at;
use crate::tier::Tier;

mod entry;
mod write;

/// 最適化の段の x87 の、翻訳の途中の状態。
#[derive(Clone, Debug)]
pub(in crate::tier) struct State {
    /// ブロックの見通し。
    pub(in crate::tier) plan: Plan,
    /// 局所変数。
    pub(in crate::tier) locals: Locals,
    /// 今の位置の分かっていること。
    pub(in crate::tier) track: Track,
    /// 周の中で入口の確かめを済ませたか。
    pub(in crate::tier) checked: bool,
    /// 周の中で (最後の FLDCW の後に) arith_ok を確かめたか。
    pub(in crate::tier) arith_checked: bool,
    /// single_ok を確かめたか。
    pub(in crate::tier) single_checked: bool,
    /// pe を確かめたか。
    pub(in crate::tier) pe_checked: bool,
    /// 今の命令が読んだ値は、次の x87 の命令がそのまま m64 へ書いて下ろすだけ (64 ビットの整数をまとめて写す書き方)。
    pub(in crate::tier) copied: bool,
    /// 次の新しい f64 の局所変数。
    pub(in crate::tier) next_value: u32,
    /// 次の RC の局所変数。
    pub(in crate::tier) next_rc: u32,
    /// 値が単精度で正確に表せると分かっている f64 の局所変数 (一度だけ書くものだけを入れる。home は入れない)。
    pub(in crate::tier) singles: Vec<u32>,
}

impl State {
    /// 周の入口の状態で、新しい局所変数を最初から使う。
    pub(in crate::tier) const fn new(plan: Plan, locals: Locals) -> State {
        State { plan, locals, track: Track::START, checked: false, arith_checked: false, single_checked: false, pe_checked: false, copied: false, next_value: locals.value_first, next_rc: locals.rc_first, singles: Vec::new() }
    }
}

/// 値を書いた相対の欄 (ビット i が欄 i)。
///
/// 欄へ値を書く [`Tier::x87_store_slot`] はこれを受け取って欄を足して返し、[`Tier::x87_mark_written`] が受け取って
/// [`abi::X87_F64`] のビットを、倍精度のビットを書いたなら立て、80 ビットの形を書いたなら下ろす。印を合わせずに捨てると
/// コンパイルが通らない (`unused_must_use` は deny) ので、ホストと次のブロックが別の形として読む誤りを書けない。
#[must_use = "値を書いた欄は x87_mark_written で印を合わせる"]
struct Written(u8);

/// 状態の記憶の `offset` への揃え `align` の即値。
fn state(offset: u32, align: u32) -> wasm_encoder::MemArg {
    at(offset, align)
}

impl Tier<'_> {
    /// 倍精度の形のブロックが遅延した C1 を、`env.float` (番号 `float`) に作らせて状態語へ入れる。
    ///
    /// # 契約
    /// - 後: kind が 0 でなければ、演算の番号と二つの値のビットから作った C1 を sw へ入れ、kind を 0 (知らない番号なら 1) にする命令を足す @test(a_deferred_c1_is_settled_at_the_entry_of_an_extended_block)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn x87_settle_c1(&mut self, float: u32) {
        let l = self.x87.locals;
        self.op(Instruction::LocalGet(l.kind));
        self.op(Instruction::If(BlockType::Empty));
        self.konst(crate::float::Op::LazyC1.number());
        self.op(Instruction::LocalGet(l.kind));
        for value in [l.c1_a, l.c1_b] {
            self.op(Instruction::LocalGet(value));
            self.konst(0);
        }
        self.op(Instruction::Call(float));
        self.op(Instruction::LocalSet(l.tmp[0]));
        self.op(Instruction::Drop);
        self.op(Instruction::LocalGet(l.sw));
        self.konst(!u32::from(C1_BIT));
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(crate::float::STATUS_SHIFT);
        self.op(Instruction::I32ShrU);
        self.konst(u32::from(C1_BIT));
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(l.sw));
        // REFUSED は最上位のビット。
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(31);
        self.op(Instruction::I32ShrU);
        self.op(Instruction::LocalSet(l.kind));
        self.op(Instruction::End);
    }

    /// 次の周へ移る前に、周をまたぐ x87 の値を写す: C1 と FIP を入口の局所変数へ、周の中で書いた欄の値を home へ。
    pub(in crate::tier) fn x87_again(&mut self) {
        if !self.x87.plan.any {
            return;
        }
        let track = self.x87.track;
        let l = self.x87.locals;
        // 遅延した C1 の値は周の中の値 (home を含む) を読むので、home を書き換える前に写す。
        match track.c1 {
            C1::Entry => {}
            C1::Zero => {
                self.konst(0);
                self.op(Instruction::LocalSet(l.kind));
                self.op(Instruction::LocalGet(l.sw));
                self.konst(!u32::from(C1_BIT));
                self.op(Instruction::I32And);
                self.op(Instruction::LocalSet(l.sw));
            }
            C1::Lazy { op, a, b } => {
                self.konst(op.code());
                self.op(Instruction::LocalSet(l.kind));
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::I64ReinterpretF64);
                self.op(Instruction::LocalSet(l.c1_a));
                self.x87_second(b);
                self.op(Instruction::LocalSet(l.c1_b));
            }
        }
        let extended = self.x87.plan.form.extended();
        for (value, home) in track.value.into_iter().zip(l.home) {
            if let Some(value) = value
                && value != home
            {
                self.op(Instruction::LocalGet(value));
                if extended {
                    self.op(Instruction::LocalGet(l.exponent(value)));
                }
            }
        }
        for (value, home) in track.value.into_iter().zip(l.home).rev() {
            if value.is_some_and(|value| value != home) {
                if extended {
                    self.op(Instruction::LocalSet(l.exponent(home)));
                }
                self.op(Instruction::LocalSet(home));
            }
        }
        if let Some(ip) = track.ip {
            self.konst(ip);
            self.op(Instruction::LocalSet(l.ip));
        }
    }

    /// 周の中の最初の x87 の作用の前で、入口の確かめが成り立たなければ命令の前の状態で抜ける。
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32) -> ())]
    pub(in crate::tier) fn x87_enter(&mut self, before: Option<Step>, step: u32) {
        if self.x87.checked {
            return;
        }
        self.x87.checked = true;
        self.op(Instruction::LocalGet(self.x87.locals.ok));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }
}

/// 遅延した C1 の演算の番号の全てが 0 でない (0 は「状態語のビット」)。
const _: () = assert!(LazyC1::ALL[0].code() == 1, "番号は 1 から");
