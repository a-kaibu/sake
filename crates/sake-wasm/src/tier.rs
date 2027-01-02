//! 最適化の段: Guest SSA (sake-ssa) のブロックから Wasm を作る。
//!
//! baseline ([`crate::emit`]) と同じ約束 (状態の記憶、import、返る理由) を守る。違うのは次の点:
//!
//! - ゲストのメモリのアクセスは baseline と同じ速い経路の表で引く ([`crate::fast`])。
//! - 演算とフラグはその場の Wasm の命令で計算する (演算の import を呼ばない)。式は sake-ssa の
//!   持ち上げが sake-cpu の alu と同じ形で作り、参照実行器との差分試験で確かめてある。
//! - 値は、作用 (メモリの読み書き) と最後の statepoint が使うものだけを本筋で計算する。途中の
//!   statepoint (命令の後の状態) は、そこで抜けるとき (作用の失敗、実行中のブロックの書き換え)
//!   だけ、抜ける枝の中で計算する。次の命令が上書きするフラグは計算しない。
//! - 値を局所変数に置くのは、作用と最後の statepoint が使う値と、二度以上使う値だけ。定数と周の入口の
//!   レジスタ・EFLAGS と、一度だけ使う演算は、使う所で式のまま書く (局所変数へ書いて読み直す命令を
//!   作らない)。
//! - 実行量は周の初めに、周の全ての命令の分があるかを確かめ、無ければ周の入口で [`Code::Short`] で
//!   返る (参照実行器が続ける)。TF が立っていれば、入口で何もせずに Interpret で返る (参照実行器が
//!   一つ実行する)。
//! - 最後の命令がブロックの先頭へ戻る (自分への直接分岐) とき、実行量が残っていれば、返らずに
//!   module の中で次の周を続ける (持ち上げる命令は TF を変えないので、TF は確かめ直さない)。

use sake_ssa::demand::{FlagsWrite, state_uses};
use sake_ssa::ir::{Block, Input, Node, Value};
use wasm_encoder::Instruction;

use crate::abi::{self, Code};
use crate::body::Body;
use crate::head::Head;
use crate::emit::at;
use crate::plan::DONE;
use self::layout::Room;
use self::sketch::{Drawn, Sketch, Style};

pub(crate) use crate::ops::operands;

mod effect;
mod entry;
mod inverse;
mod lazy;
mod layout;
mod region;
mod round;
mod sketch;
mod store;
mod mmx;
mod x87;
mod xmm;

mod code;
mod hoisted;
use self::hoisted::Hoisted;
mod prepare;
pub use self::prepare::{Prepared, prepare};
pub(crate) use self::prepare::{wide, prepare_recycling, optimize};

/// 局所変数: 0 は引数 `budget`、1 は完了した周の命令数の合計 (i64)、2 から周の入口の
/// レジスタ 8 つと EFLAGS、その後に値 (値の番号の順)、その後に作業用が二つ (`status`・`entry`)。
const ENTRY: u32 = 2;
const ENTRY_FLAGS: u32 = 10;
const FIRST_VALUE: u32 = 11;

impl crate::divide::Stack for Tier<'_> {
    fn value(&mut self, value: Value) {
        Tier::value(self, value);
    }

    fn op(&mut self, instruction: Instruction<'static>) {
        Tier::op(self, instruction);
    }

    fn depth(&self) -> u32 {
        self.code.depth()
    }
}

struct Tier<'a> {
    block: &'a Block,
    /// 出口の命令列を詰めるか。翻訳時だけ用い、実行器には渡さない。
    compact_exits: bool,
    code: Body,
    /// 同じ整数命令内の失敗が共通に抜ける block の深さ。
    fault_exit: Option<u32>,
    /// 本筋で計算した値。
    done: Vec<bool>,
    /// 作用ごとの読み出しの値。
    loaded: Vec<Option<usize>>,
    /// 本筋で計算する値 (作用と最後の statepoint から辿れる値) の番号を、決まる時の順に (同じ時なら番号の順) 並べたもの。使う値は使う値より
    /// 前に来る (値の時は使う値の時の最大)。
    order: Vec<usize>,
    /// [`Tier::order`] のうち、次に見る位置。
    next: usize,
    /// 抜け道で要る値 (抜け道ごとに使い直す)。
    need: Vec<bool>,
    /// 抜け道で計算する値の順 (再利用する作業表)。
    pending: Vec<usize>,
    /// 局所変数に置かず、使う所で式のまま書く値 ([`inlined`])。
    inline: Vec<bool>,
    /// 作業用の局所変数。
    status: u32,
    /// `chain` の関数の番号 ([`Head::chain`])。
    chain: u32,
    /// 速い経路の表の項目の番地の局所変数 ([`crate::fast`])。
    entry: u32,
    /// 広いアクセスの、領域の中の番地の作業用の局所変数 (`entry` とは別。表の項目の番地を残し、使い回しが効くようにする)。
    wide: u32,
    /// 周の前に項目の番地・頁・領域の番地を計算するのに使う局所変数の番号 (番地 2 つ分)。
    entries: [u32; 6],
    /// 周の前に計算した、周で変わらない番地のアクセスの三つ組 (周の中では変わらない)。
    hoisted: smallvec::SmallVec<[Hoisted; 2]>,
    /// `entry` に項目の番地の残っている番地の値 (1・2・4 バイトの読み書きは entry を書き換えない)。
    located: Option<Value>,
    /// 直前に 8 バイト書いた番地の値: 書き込みが成功した道では、メモリの 8 バイトは x87 の局所変数 `fwd` の
    /// 内容と同じ (書き込める頁は読めるので、同じ番地の読み出しは失敗しない)。間に他の書き込みがあれば無し
    /// (別名の頁で変えうる)。x87 か MMX の内部の書き込みだけが着く (見える書き込みは SSA の転送が除く)。
    forwarded: Option<Value>,
    /// レジスタ 8 つ (番号の順) のうち、最後の statepoint が入口の値のまま残すもの (領域では、どの命令の後も残すもの:
    /// [`entry::Untouched`])。どの周の入口でも
    /// 記憶の値と同じなので、その値で抜けるときは記憶へ書き戻さない (EFLAGS は書き方 [`flags_write`] が決める)。
    kept: [bool; 8],
    /// `env.flags` の関数の番号 ([`Head::flags`])。
    flags: u32,
    /// 周を繰り返すとき、次の周の入口の EFLAGS の局所変数を最後の statepoint の EFLAGS の値そのものにするか
    /// (本筋が遅延したフラグの決めるビットを入口から読むとき)。偽なら遅延した形の前の EFLAGS を置く。
    loop_full: bool,
    /// 最後の statepoint の EIP がブロックの先頭になりうるか (周を繰り返す道を作るか)。
    loops: bool,
    /// 最後の statepoint の EFLAGS の書き方。周を繰り返した後に周の入口で抜けるとき、これに従って書く。
    loop_flags: FlagsWrite,
    /// 周を繰り返した後の、周の入口の遅延したフラグの引数 a・b の局所変数 (loop_flags が Lazy のとき)。
    loop_a: u32,
    loop_b: u32,
    /// 出口を共用する直接分岐の周だけ、残りが 0 以外で一周分に足りないことを示す局所変数。
    partial: Option<u32>,
    /// 速い経路の表の先頭と領域の先頭の読み方 (読み書きが二つ以上あれば入口で局所変数へ読む)。
    bases: crate::fast::Bases,
    /// SSE の計算の作業用の f64 の局所変数の最初の番号 (f32 はその [`crate::emit::FLOAT_LOCALS`] 個後)。浮動小数点の
    /// 作用があるブロックだけが宣言する。
    floats: u32,
    /// MXCSR が速い経路の値か (1 か 0) の i32 の局所変数 (浮動小数点の作用があるブロックだけ)。ブロックの中では MXCSR は
    /// 変わらない (変えうる計算は参照実行器へ抜ける) ので、入口で一度だけ読む。
    fast_mxcsr: u32,
    /// XMM の半分の局所変数の割り当て ([`xmm`])。
    xmm: xmm::Plan,
    /// 抜けるときに記憶へ書き戻す半分 (ここまでに書いた半分。周を繰り返すなら書く半分の全て)。
    xmm_dirty: u16,
    /// 半分ごとに、周の中で作った下位のスカラー値について分かること。入口の値には仮定を置かない。
    xmm_known: [Option<sake_cpu::ieee::Size>; xmm::HALVES],
    /// 半分ごとに、上の精度で符号付き i32 から作った値か (ビット half)。
    xmm_i32_origin: u16,
    /// MXCSR を確かめたか (周の中で最初に確かめる計算の後は、MXCSR は既定と分かっている: ブロックは一本道で、MXCSR は
    /// ブロックの中で変わらない)。
    mxcsr_checked: bool,
    /// XMM ごとに、v128 の写しの局所変数が二つの半分の局所変数と同じ値か (ビット xmm)。
    vec_valid: u8,
    /// XMM ごとに、全ての欄が (この周のパックの計算が作った) 正規化数か 0 と分かっている大きさ。
    vec_known: [Option<sake_cpu::ieee::Size>; 8],
    /// XMM ごとに、v128 の写しが半分の局所変数より新しいか (ビット xmm。vec_valid に含まれる)。
    vec_stale: u8,
    /// x87 の翻訳の途中の状態 ([`x87`])。
    x87: x87::State,
    /// MMX の翻訳の途中の状態 ([`mmx`])。
    mmx: mmx::State,
    /// 領域の中のブロックなら、領域の全てのブロックが共に使う局所変数 ([`region`])。
    region: Option<region::Shared>,
}

/// 値の局所変数。周の入口のレジスタ・EFLAGS の値は、周の入口の局所変数そのもの (写さない)。
fn local(block: &Block, value: Value) -> u32 {
    match block.nodes.get(value.index()) {
        Some(Node::Input(Input::Reg(reg))) => ENTRY.saturating_add(reg.number()),
        Some(Node::Input(Input::Flags)) => ENTRY_FLAGS,
        Some(Node::Packed(op)) => match op.0 {},
        Some(Node::Const(_) | Node::Input(Input::FsBase | Input::GsBase) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => {
            FIRST_VALUE.saturating_add(value.0)
        }
    }
}

/// 入口の状態 `input` の状態の記憶の中の位置。
const fn input_offset(input: Input) -> u32 {
    match input {
        Input::Reg(reg) => abi::REGS.saturating_add(reg.number().saturating_mul(4)),
        Input::Flags => abi::FLAGS,
        Input::FsBase => abi::FS_BASE,
        Input::GsBase => abi::GS_BASE,
    }
}

/// 入口で読み、抜けるときに書くレジスタの欄 (番号の順)。EFLAGS の欄は [`Tier::store_flags`] だけが
/// 遅延したフラグの欄と一緒に書く。
const REG_SLOTS: [(u32, u32); 8] = [
    (0, abi::REGS),
    (1, abi::REGS.saturating_add(4)),
    (2, abi::REGS.saturating_add(8)),
    (3, abi::REGS.saturating_add(12)),
    (4, abi::REGS.saturating_add(16)),
    (5, abi::REGS.saturating_add(20)),
    (6, abi::REGS.saturating_add(24)),
    (7, abi::REGS.saturating_add(28)),
];

impl Tier<'_> {
}

/// 状態の記憶の `offset` への 4 バイトの揃えの即値。
fn at_state(offset: u32) -> wasm_encoder::MemArg {
    at(offset, 2)
}

/// ブロック `block` (約束の成り立つもの) の module。命令が一つも無ければ `None`。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックか、命令が一つも無いか、数が 32 ビットに収まらなければ `None`
/// - 後: Guest SSA のブロック `block` の最適化の段の module: baseline と同じ約束 (状態の記憶・import・返る理由) で、参照実行器と同じ結果になる。TF が立っていれば何もせずに Interpret、周の命令の分の実行量が無ければ周の入口で Short、自分の先頭へ戻るなら module の中で次の周を続ける @test(optimized_blocks_run_the_same_as_the_reference) @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(registers_the_loop_keeps_are_not_written_back)
#[must_use]
pub fn module(head: &Head, block: &Block) -> Option<Vec<u8>> {
    module_with_exits(head, block, true, sake_cpu::ieee::Size::Double)
}

/// 先頭のアドレスの順に並んだブロック `blocks` を一つにした module (一つだけなら [`module_with_exits`])。
///
/// # 契約
/// - 拒む: ブロックが無いか、module にできないブロックがあれば `None`
/// - 後: 一つなら [`module_with_exits`]、二つ以上なら [`region::module`] @test(joined_programs_match_the_reference)
pub(crate) fn module_of(head: &Head, blocks: &[Block], continuation: Option<&crate::region::Continuation>, inlined: Option<&crate::region::Inlined>, compact_exits: bool, native: sake_cpu::ieee::Size) -> Option<Vec<u8>> {
    match blocks {
        [block] => module_with_exits(head, block, compact_exits, native),
        _ => region::module(head, blocks, continuation, inlined, compact_exits, native),
    }
}

/// 作用が局所変数の番号で受け取る値。XMM の欄の書き込みの値は使う所で積むので無い。
///
/// # 契約
/// - 後: XMM の欄の書き込みなら無し、他は作用の受け取る値 @test(optimized_blocks_run_the_same_as_the_reference)
fn placed(effect: &sake_ssa::ir::Effect) -> impl Iterator<Item = Value> {
    let stacked = matches!(effect, sake_ssa::ir::Effect::XmmStore { .. });
    (!stacked).then(|| effect.operands()).into_iter().flatten()
}

/// # 契約
/// - 拒む: module と同じ
/// - 後: module と同じ境界の Wasm を作る。compact_exits は出口の命令の書き方だけを、native は `env.float` の無い頭のブロックが x87 を計算する精度を選ぶ @test(compact_exits_are_enabled_by_default_and_change_only_the_emission)
pub(crate) fn module_with_exits(head: &Head, block: &Block, compact_exits: bool, native: sake_cpu::ieee::Size) -> Option<Vec<u8>> {
    let sketch = Sketch::alone(block, x87::Form::of(head, native))?;
    let Sketch { last, count, need, loops, .. } = sketch;
    let room = Room::of(&sketch)?;
    // 読み書きが二つ以上か、読み書きのある周を繰り返しうるなら、表の先頭と領域の先頭を入口で一度だけ読む
    // (繰り返さない一つの読み書きなら読む回数は同じ)。
    let shared = block.effects.len() >= 2 || (loops && !block.effects.is_empty());
    let code = Body::with_capacity(block.nodes.len().saturating_mul(16));
    let Drawn { mut tier, times, size } = sketch.draw(head, room, code, Style { compact_exits, shared_bases: shared, region: None });
    // 周を繰り返さないブロックでは、記憶のレジスタはどの抜け道でも入口の値なので、入口の値のままの欄は書かない。
    tier.kept = if loops { entry::kept(block) } else { [true; 8] };
    tier.prologue(entry::entry_reads(block, tier.kept));
    tier.load_halves();
    tier.materialize_entry(need);
    crate::fast::load_bases(&mut tier.code, tier.bases);
    if size.floats {
        tier.load_fast_mxcsr();
    }
    tier.x87_entry();
    tier.mmx_entry();
    // 周を繰り返すなら、どの抜け道でも前の周が書いた半分を書き戻す。
    if loops {
        tier.xmm_dirty = tier.xmm.written;
        // 定数は周で変わらないので、周の前で一度だけ局所変数へ計算する。
        tier.hoist_invariants();
    }
    if tier.partial.is_some() {
        // 最初の一周の実行量だけを入口で確かめる。反復中は周の終わりで次の一周分を確かめる。
        crate::plan::short_of(&mut tier, count, false);
        tier.leave_before_start(Code::Short);
        tier.op(Instruction::Loop(wasm_encoder::BlockType::Result(wasm_encoder::ValType::I32)));
    } else {
        // $short: 周の入口で実行量が足りなければ、入口の状態を書き戻して返る。
        tier.op(Instruction::Block(wasm_encoder::BlockType::Empty));
        if loops {
            tier.op(Instruction::Loop(wasm_encoder::BlockType::Empty));
        }
        crate::plan::short_of(&mut tier, count, loops);
        tier.short_if();
    }
    tier.steps(&times)?;
    if loops {
        tier.again(last, count);
        // 最後の周の分も、繰り返すかを決める前に DONE へ足してある。
        tier.exit(Some(last), 0, Code::Next);
        tier.op(Instruction::End);
    } else {
        tier.exit(Some(last), count, Code::Next);
    }
    if tier.partial.is_none() {
        tier.op(Instruction::End);
        tier.exit(None, 0, Code::Short);
    }
    tier.op(Instruction::End);
    Some(size.wrap(head, &tier.code))
}
