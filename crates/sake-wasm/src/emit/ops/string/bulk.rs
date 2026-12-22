//! REP MOVS・REP STOS の、一つの頁の中の続く回をまとめて進める経路。
//!
//! 実ゲームは画面と音の写しを REP MOVS で行い、体験版の 113f では実行した命令の 1 割を超える。一回ずつの形は、回ごとに表を
//! 二度引き、レジスタを書き戻し、実行量を確かめる。ここでは、次の全てが成り立つ回の数を先に求め、領域の中を一度に写す:
//!
//! - 上向き (DF が 0)
//! - 読む側と書く側が、それぞれ今の頁の中に収まり、速い経路の表 ([`crate::fast`]) に載っている (アクセスは失敗せず、
//!   翻訳したコードの頁へも書かない)
//! - 進めた後に、ECX が 1 以上、実行量が 1 以上残る (最後の一回は呼び手の一回ずつの形が実行し、ECX が 0 になる終わりと
//!   実行量の尽きる所をいつもの順で決める)
//!
//! 命令の数は進めた回の数だけ増やすので、参照実行器と同じ数になる。写す先が写す元より後ろで重なる MOVS (同じ並びを
//! 繰り返して広げる) は、領域の中の番地で見分けて (別名の頁でも同じ)、一要素ずつ前から写す。

use sake_cpu::inst::{Seg, StrOp};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::{BlockType, Instruction};

use crate::emit::{Emit, FIRST_REG, Local, STEPS};
use crate::fast::{self, Bases, READ_TAG, WRITE_TAG};

/// まとめて進める回の数の下限。これより少なければ、確かめる命令の方が一回ずつの形より重い。
const LEAST: u32 = 4;

/// 次の番地の要素を読み書きする命令。
///
/// # 契約
/// - 後: 幅 `width` の、ゲストの記憶の読み出しと書き込みの命令 (揃えは問わない)
fn moves(width: Width) -> (Instruction<'static>, Instruction<'static>) {
    match width {
        Width::W8 => (Instruction::I32Load8U(fast::guest(0, 0)), Instruction::I32Store8(fast::guest(0, 0))),
        Width::W16 => (Instruction::I32Load16U(fast::guest(0, 0)), Instruction::I32Store16(fast::guest(0, 0))),
        Width::W32 => (Instruction::I32Load(fast::guest(0, 0)), Instruction::I32Store(fast::guest(0, 0))),
    }
}

impl Emit {
    /// レジスタ `reg` に `by` を足す (影を通さず、命令の前の値を進める)。
    ///
    /// # 契約
    /// - 前: `reg` の影が無い @caller
    /// - 後: レジスタ `reg` に局所変数 `by` を足す (`down` なら引く) 命令を足す
    /// - 変える: self.code
    fn advance(&mut self, reg: Reg, by: Local, down: bool) {
        self.old_reg(reg);
        self.get(by);
        self.op(if down { Instruction::I32Sub } else { Instruction::I32Add });
        self.op(Instruction::LocalSet(FIRST_REG.saturating_add(reg.number())));
    }

    /// 局所変数 `count` を、スタックの上の値との小さい方 (符号なし) にする。
    ///
    /// # 契約
    /// - 後: `count` を、`count` とスタックの上の値の小さい方にする命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn at_most(&mut self, count: Local) {
        let bound = self.keep();
        self.get(count);
        self.get(bound);
        self.get(count);
        self.get(bound);
        self.op(Instruction::I32LtU);
        self.op(Instruction::Select);
        self.set(count);
    }

    /// 番地 `addr` の、領域の中の番地。表に載っていなければすぐ外のブロックを抜ける。
    ///
    /// # 契約
    /// - 後: 印 `tag` が合えば `addr` の領域の中の番地を持つ局所変数。合わなければすぐ外のブロックを抜ける命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 印の位置は呼ぶ側の定数
    #[flux_rs::spec(fn(&mut Self, u32, Local) -> Local)]
    fn located(&mut self, tag: u32, addr: Local) -> Local {
        let entry = self.temp();
        fast::locate(&mut self.code, tag, addr.0, 1, entry.0, Bases::State);
        self.keep()
    }
}

/// REP MOVS・REP STOS の続く回を、頁と実行量の許すだけまとめて進める。進められなければ何もしない。
///
/// # 契約
/// - 前: ECX は 0 でなく、実行量が 1 以上残り、影は空で、番地は 32 ビット。`op` は Movs か Stos @caller
/// - 後: 進めた回の数だけメモリ・ESI (Movs だけ)・EDI・ECX・命令の数を進める命令を足す。進めた後も ECX と残りの実行量は 1 以上 @test(repeated_moves_and_stores_run_the_same)
/// - 変える: e
pub(super) fn bulk(e: &mut Emit, op: StrOp, width: Width, seg: Seg) {
    let shift = width.bytes().trailing_zeros();
    e.op(Instruction::Block(BlockType::Empty));
    e.old_flag(Flags::DF);
    e.old_reg(Reg::Ecx);
    e.konst(LEAST);
    e.op(Instruction::I32LeU);
    e.op(Instruction::I32Or);
    e.op(Instruction::BrIf(0));
    // 最後の一回を残す。
    e.old_reg(Reg::Ecx);
    e.konst(1);
    e.op(Instruction::I32Sub);
    let count = e.keep();
    let source = (op == StrOp::Movs).then(|| {
        e.segment(seg);
        e.old_reg(Reg::Esi);
        e.op(Instruction::I32Add);
        e.keep()
    });
    e.old_reg(Reg::Edi);
    let target = e.keep();
    for at in source.into_iter().chain([target]) {
        // 頁の終わりまでに収まる要素の数。
        e.konst(sake_guestmem::PAGE);
        e.get(at);
        e.konst(fast::IN_PAGE);
        e.op(Instruction::I32And);
        e.op(Instruction::I32Sub);
        e.konst(shift);
        e.op(Instruction::I32ShrU);
        e.at_most(count);
    }
    // 残りの実行量から最後の一回を引いた数 (count より小さいときだけ選ぶので、32 ビットに収まる)。
    let room = [Instruction::LocalGet(0), Instruction::LocalGet(STEPS), Instruction::I64Sub, Instruction::I64Const(1), Instruction::I64Sub];
    e.get(count);
    for instruction in room.iter().cloned() {
        e.op(instruction);
    }
    e.op(Instruction::I32WrapI64);
    e.get(count);
    e.op(Instruction::I64ExtendI32U);
    for instruction in room {
        e.op(instruction);
    }
    e.op(Instruction::I64LtU);
    e.op(Instruction::Select);
    e.set(count);
    e.get(count);
    e.konst(LEAST);
    e.op(Instruction::I32LtU);
    e.op(Instruction::BrIf(0));
    let from = source.map(|source| e.located(READ_TAG, source));
    let to = e.located(WRITE_TAG, target);
    e.get(count);
    e.konst(shift);
    e.op(Instruction::I32Shl);
    let len = e.keep();
    match from {
        Some(from) => copy(e, width, from, to, len),
        None => fill(e, width, to, len),
    }
    if source.is_some() {
        e.advance(Reg::Esi, len, false);
    }
    e.advance(Reg::Edi, len, false);
    e.advance(Reg::Ecx, count, true);
    e.op(Instruction::LocalGet(STEPS));
    e.get(count);
    e.op(Instruction::I64ExtendI32U);
    e.op(Instruction::I64Add);
    e.op(Instruction::LocalSet(STEPS));
    e.op(Instruction::End);
}

/// 領域の中の `from` から `to` へ `len` バイトを、一要素ずつ前から写したのと同じに写す。
///
/// # 契約
/// - 後: `to` が `from` 以上 `from + len` 未満なら一要素ずつ、でなければ一度に写す命令を足す (`from` と `to` は変えうる) @test(repeated_moves_and_stores_run_the_same)
/// - 変える: e
fn copy(e: &mut Emit, width: Width, from: Local, to: Local, len: Local) {
    e.get(to);
    e.get(from);
    e.op(Instruction::I32Sub);
    e.get(len);
    e.op(Instruction::I32LtU);
    e.op(Instruction::If(BlockType::Empty));
    each(e, width, to, len, |e, load| {
        e.get(from);
        e.op(load);
        e.get(from);
        e.konst(width.bytes());
        e.op(Instruction::I32Add);
        e.set(from);
    });
    e.op(Instruction::Else);
    for local in [to, from, len] {
        e.get(local);
    }
    e.op(Instruction::MemoryCopy { src_mem: 1, dst_mem: 1 });
    e.op(Instruction::End);
}

/// 領域の中の `to` から `len` バイトを累算器の値で埋める。
///
/// # 契約
/// - 後: 累算器の全てのバイトが同じなら一度に、でなければ一要素ずつ埋める命令を足す (`to` は変えうる) @test(repeated_moves_and_stores_run_the_same)
/// - 変える: e
fn fill(e: &mut Emit, width: Width, to: Local, len: Local) {
    e.old_part(RegRef::accumulator(width));
    let value = e.keep();
    let at_once = |e: &mut Emit| {
        for local in [to, value, len] {
            e.get(local);
        }
        e.op(Instruction::MemoryFill(1));
    };
    let bytes = match width {
        Width::W8 => return at_once(e),
        Width::W16 => 0x0101,
        Width::W32 => 0x0101_0101,
    };
    // 下位のバイトを全てのバイトに並べた値と同じか。
    e.get(value);
    e.konst(0xFF);
    e.op(Instruction::I32And);
    e.konst(bytes);
    e.op(Instruction::I32Mul);
    e.get(value);
    e.op(Instruction::I32Eq);
    e.op(Instruction::If(BlockType::Empty));
    at_once(e);
    e.op(Instruction::Else);
    each(e, width, to, len, |e, _| e.get(value));
    e.op(Instruction::End);
}

/// `to` から `len` バイトの要素ごとに、`next` が積む値を前から書く。`next` は要素を読む命令を受け取る。
///
/// # 契約
/// - 前: `len` は 0 でない幅の倍数 @caller
/// - 後: 要素ごとに `next` の値を書き、`to` を `len` だけ進める命令を足す
/// - 変える: e
fn each(e: &mut Emit, width: Width, to: Local, len: Local, next: impl FnOnce(&mut Emit, Instruction<'static>)) {
    let (load, store) = moves(width);
    e.get(to);
    e.get(len);
    e.op(Instruction::I32Add);
    let end = e.keep();
    e.op(Instruction::Loop(BlockType::Empty));
    e.get(to);
    next(e, load);
    e.op(store);
    e.get(to);
    e.konst(width.bytes());
    e.op(Instruction::I32Add);
    e.op(Instruction::LocalTee(to.0));
    e.get(end);
    e.op(Instruction::I32Ne);
    e.op(Instruction::BrIf(0));
    e.op(Instruction::End);
}
