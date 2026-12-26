//! 持ち上げ: 命令の列 (sake-cpu の解読) から一つのブロックを作る。
//!
//! 命令の意味は参照実行器 (sake-cpu の `exec`) の `Ctx::execute` と同じ順に写す: 読み出しは
//! 命令の前の状態 (`old`) から、書き込みは命令の後の状態 (`next`) へ、メモリへの書き込みは
//! 命令の最後に一つだけ。持ち上げない命令の前でブロックを終える ([`Stop`])。

use alloc::vec::Vec;

use sake_cpu::alu::Shift;
use sake_cpu::decode::decode;
use sake_cpu::exec::{BlockLimit, Bus, Gate, fetch_decode};
use sake_cpu::inst::{AddrSize, Alu, Atomicity, Count, Inst, MemRef, Op, Place, Seg, Unary, Value as Operand};
use sake_cpu::{Flags, Reg, RegRef, Width};

use crate::build::{Builder, Shift3};
use crate::flags::Status;
use crate::ir::{Bin, Block, Chunk, Effect, Input, Lazy, Node, State, Step, Stop, Value};
use crate::support::{Support, support};

mod control;
mod mmx;
mod outline;
mod sse;
mod string;
mod x87;

pub use self::outline::{Ending, Outline, outline};
pub(crate) use self::outline::outlined;
pub use self::mmx::lifted as mmx_lifted;
pub(crate) use self::mmx::carried as mmx_carried;
pub use self::sse::lifted as sse_lifted;
pub use self::x87::lifted as x87_lifted;

/// 次の命令が、作りかけのブロックに入るか ([`Extent::take`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 入り、ブロックは続く。
    Inside,
    /// 入り、ブロックはこの命令で終わる (分岐・呼び出し・復帰)。
    Last,
    /// 入らない。ブロックはこの命令の前で、この理由で終わる。
    Before(Stop),
}

/// ブロックの区切りを命令の種類から決める所。持ち上げと、翻訳する前に参照実行器で走らせる区切り (sake-wasm) が同じ答えを使う。二つの
/// 区切りが違うと、参照実行器で走らせた間に数えた入口が翻訳したブロックの途中の命令になり、一つのブロックをその途中の命令ごとに訳し直す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    /// x87 の命令が入った。
    x87: bool,
    /// MMX の命令が入った。
    mmx: bool,
}

impl Extent {
    /// 次の命令 `op` をブロックに入れるかを決める。
    ///
    /// # 契約
    /// - 後: 逆の方の組 (x87 と MMX) の命令が既に入っていれば Before(Shared)、持ち上げない命令なら Before(Unlifted)、分岐・呼び出し・復帰なら Last、それ以外は Inside @test(the_extent_ends_where_the_lifter_does) @test(x87_and_mmx_never_share_a_block)
    /// - 変える: self.x87, self.mmx
    pub const fn take(&mut self, op: Op) -> Reach {
        // x87 と MMX は同じレジスタを違う形で持つので、逆の方の命令からは次のブロックにする。
        self.x87 |= matches!(op, Op::X87(_));
        // メモリから読む CVTPI2PS・CVTPI2PD は MM レジスタにも x87 の状態にも触れないので、x87 と同じブロックに入る。
        self.mmx |= matches!(op, Op::Mmx(mmx) if !matches!(mmx, sake_cpu::inst::mmx::Mmx::FromInts { src: sake_cpu::inst::mmx::Mm::Mem(_), .. }));
        if self.x87 && self.mmx {
            return Reach::Before(Stop::Shared);
        }
        match support(op) {
            Support::Body => Reach::Inside,
            Support::Branch => Reach::Last,
            Support::Stops(_) => Reach::Before(Stop::Unlifted),
        }
    }
}

/// SHL・SHR・SAR の持ち上げるシフト。
const fn shift3(op: Shift) -> Option<Shift3> {
    match op {
        Shift::Shl => Some(Shift3::Shl),
        Shift::Shr => Some(Shift3::Shr),
        Shift::Sar => Some(Shift3::Sar),
        Shift::Rol | Shift::Ror | Shift::Rcl | Shift::Rcr => None,
    }
}

/// `start` からのブロックを作る。命令は `bus` から読む (読めない命令の前で終わる)。`gate` の範囲に
/// ある命令 (最初の命令を除く) の前と、命令を `limit` 個入れた後でも終わる。
///
/// # 契約
/// - 後: `start` からの命令を、上限 `limit` 個まで、読めないか持ち上げない命令の前、`gate` の範囲の命令 (最初を除く) の前、または分岐の後まで写したブロック。約束 (Block::well_formed) が成り立つ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(every_unlifted_kind_ends_the_block_before_it) @test(a_block_stops_before_an_unreadable_instruction)
/// - 変える: bus
/// - 順序: 命令のバイトを start から順に読む @test(lifted_blocks_and_their_rewrites_match_the_reference)
///
/// 篩型で絞らない: 番地は 32 ビットで巡回し、どの値からでも読み始める
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit) -> Block)]
pub fn lift<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit) -> Block {
    lift_recycling(bus, start, gate, limit, Vec::new())
}

/// `lift` と同じブロック。既存の節の確保領域を空にして使い回す。
/// # 契約
/// - 後: 領域の以前の内容によらず `lift` と同じ結果 @test(recycled_nodes_do_not_change_lift_or_simplify)
/// - 変える: bus
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit, Vec<Node>) -> Block)]
pub fn lift_recycling<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit, nodes: Vec<Node>) -> Block {
    lift_with(start, gate, limit, nodes, |eip| fetch_decode(bus, eip).ok())
}

/// メモリや実行器のない入力。先頭を `start` に置いた連続する命令バイトだけを読む。
///
/// # 契約
/// - 後: [`lift`] と同じ区切り・命令の意味。番地は 32 ビットで巡回し、入力の末尾を越える命令の前で止まる @test(byte_input_matches_the_lift_from_memory) @test(the_compiler_respects_gate_limit_and_wrapping_addresses)
#[must_use]
///
/// 篩型で絞らない: 番地は巡回し、切れ端はどの長さでも (get が範囲を確かめる)
pub fn lift_bytes(start: u32, bytes: &[u8], gate: Option<Gate>, limit: BlockLimit) -> Block {
    lift_with(start, gate, limit, Vec::new(), |eip| {
        let offset = usize::try_from(eip.wrapping_sub(start)).ok()?;
        decode(bytes.get(offset..)?, eip).ok()
    })
}

/// 上限 `limit`、境界、解読、持ち上げ、分岐の順で終端を判定し、命令ごとに statepoint を残す。
fn lift_with<F: FnMut(u32) -> Option<Inst>>(start: u32, gate: Option<Gate>, limit: BlockLimit, mut nodes: Vec<Node>, mut fetch: F) -> Block {
    nodes.clear();
    let mut b = Builder { nodes, ..Builder::default() };
    let (regs, flags) = b.entry();
    let fs = b.push(Node::Input(Input::FsBase));
    let gs = b.push(Node::Input(Input::GsBase));
    let mut lifter = Lifter { b, now: Regs { regs }, flags, fs, gs, steps: Vec::new(), lazy: None };
    let mut extent = Extent::default();
    let (end, stop) = walk(start, gate, limit, |eip| {
        let inst = fetch(eip).ok_or(Stop::Undecodable)?;
        let next = eip.wrapping_add(u32::from(inst.len));
        let reach = extent.take(inst.op);
        if let Reach::Before(stop) = reach {
            return Err(stop);
        }
        if !lifter.instruction(inst.op, inst.atomicity, inst.len, next) {
            return Err(Stop::Unlifted);
        }
        Ok((next, reach == Reach::Last))
    });
    Block { start, end, nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// `start` から命令を順に `take` へ渡し、終わった番地と理由を返す。`take` は番地の命令を足し、次の番地と、そこで
/// 終わる命令 (分岐など) かを返す。足せなければ理由を返す。
///
/// # 契約
/// - 前: `take` は足せない命令では何も足さない @caller
/// - 後: 上限 `limit` の命令の数、二つ目からの命令の `gate` の入口、`take` が断った理由の順に確かめて、足した命令の次の番地と理由 @test(a_long_run_stops_at_the_limit) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
///
/// 篩型で絞らない: 番地は巡回し、どの値でもよい
pub(crate) fn walk<A: Copy + Ord, F: FnMut(A) -> Result<(A, bool), Stop>>(start: A, gate: Option<Gate<A>>, limit: BlockLimit, mut take: F) -> (A, Stop) {
    let (mut at, mut count) = (start, 0usize);
    loop {
        if limit.reached(count) {
            return (at, Stop::Limit);
        }
        if count > 0 && gate.is_some_and(|gate| gate.contains(at)) {
            return (at, Stop::Gate);
        }
        match take(at) {
            Ok((next, last)) => {
                at = next;
                if last {
                    return (at, Stop::Branch);
                }
            }
            Err(stop) => return (at, stop),
        }
        count = count.saturating_add(1);
    }
}

/// レジスタの値。
#[derive(Clone, Copy, Debug)]
struct Regs {
    regs: [Value; 8],
}

impl Regs {
    /// レジスタ `reg` の値の置き場。
    const fn slot(&mut self, reg: Reg) -> &mut Value {
        match reg {
            Reg::Eax => &mut self.regs[0],
            Reg::Ecx => &mut self.regs[1],
            Reg::Edx => &mut self.regs[2],
            Reg::Ebx => &mut self.regs[3],
            Reg::Esp => &mut self.regs[4],
            Reg::Ebp => &mut self.regs[5],
            Reg::Esi => &mut self.regs[6],
            Reg::Edi => &mut self.regs[7],
        }
    }

    /// レジスタ `reg` の値。
    const fn get(mut self, reg: Reg) -> Value {
        *self.slot(reg)
    }
}

struct Lifter {
    b: Builder,
    now: Regs,
    flags: Value,
    fs: Value,
    gs: Value,
    steps: Vec<Step>,
    /// 今の EFLAGS (`flags`) の遅延した形 (あれば)。
    lazy: Option<Lazy>,
}

impl Lifter {
    /// 一つの命令を足す。持ち上げない命令なら、何も足さずに `false`。
    #[flux_rs::spec(fn(&mut Self, Op, Atomicity, u8, u32) -> bool)]
    fn instruction(&mut self, op: Op, atomicity: Atomicity, len: u8, next: u32) -> bool {
        let mark = self.b.mark();
        let at = next.wrapping_sub(u32::from(len));
        let mut exec = Exec { b: &mut self.b, old: self.now, next: self.now, fs: self.fs, gs: self.gs, store: None, flags: Status::new(self.flags, self.lazy), at, len };
        let eip = match support(op) {
            Support::Branch => exec.branch(op, next),
            Support::Body => exec.body(op).then(|| exec.b.c(next)),
            Support::Stops(_) => None,
        };
        let (after, (flags, lazy), store) = (exec.next, exec.flags.finish(), exec.store);
        let Some((eip, first, end)) = self.b.close(mark, eip, store) else { return false };
        (self.now, self.flags, self.lazy) = (after, flags, lazy);
        self.steps.push(Step { first, end, after: State { regs: after.regs, flags, eip }, atomicity, lazy });
        true
    }
}

/// 一つの命令の持ち上げの文脈 (参照実行器の `Ctx` と同じ形)。
struct Exec<'a> {
    b: &'a mut Builder,
    old: Regs,
    next: Regs,
    fs: Value,
    gs: Value,
    /// 命令の最後に足すメモリへの書き込み (書き込みか広い書き込み)。
    store: Option<Effect>,
    /// EFLAGS。
    flags: Status<Width>,
    /// 命令の番地。
    at: u32,
    /// 命令のバイト数。
    len: u8,
}



impl Exec<'_> {
    /// 命令の前のレジスタの部分 `at` の値 (上位は 0)。
    fn old_part(&mut self, at: RegRef) -> Value {
        let reg = self.old.get(at.reg);
        self.b.extract(reg, at.part)
    }

    /// 命令の後のレジスタの部分 `at` を `value` にする (他の部分はそのまま)。
    fn set_part(&mut self, at: RegRef, value: Value) {
        let reg = self.next.get(at.reg);
        let new = self.b.insert(reg, at.part, value);
        *self.next.slot(at.reg) = new;
    }

    /// 命令の後のレジスタ `reg` を `value` にする。
    const fn set_reg(&mut self, reg: Reg, value: Value) {
        *self.next.slot(reg) = value;
    }

    /// セグメントの基底を足す前の実効アドレス (`regs` の値で)。
    fn offset(&mut self, regs: Regs, mem: MemRef) -> Value {
        let mut sum = self.b.c(mem.disp);
        if let Some(base) = mem.base {
            sum = self.b.bin(Bin::Add, regs.get(base), sum);
        }
        if let Some((index, scale)) = mem.index {
            let scaled = self.b.bin_c(Bin::Shl, regs.get(index), u32::from(scale & 3));
            sum = self.b.bin(Bin::Add, sum, scaled);
        }
        self.wrap(sum, mem.addr)
    }

    /// 番地を番地の幅で回す。32 ビットならそのまま (式を足さない)。
    fn wrap(&mut self, value: Value, addr: AddrSize) -> Value {
        match addr {
            AddrSize::A32 => value,
            AddrSize::A16 => self.b.bin_c(Bin::And, value, addr.mask()),
        }
    }

    /// セグメント `seg` の基底 (平らなら 0)。
    fn segment(&mut self, seg: Seg) -> Value {
        match seg {
            Seg::Flat => self.b.c(0),
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        }
    }

    /// レジスタ `regs` の値での `mem` の番地 (セグメントの基底を足した後)。
    fn address(&mut self, regs: Regs, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        let base = self.segment(mem.seg);
        self.b.bin(Bin::Add, base, offset)
    }

    /// 命令の前の状態から読んだ `place` の幅 `width` の値 (メモリなら読み出しの作用を足す)。
    fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.old_part(reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.b.load(width, addr)
            }
        }
    }

    /// 相手 `operand` の値 (即値は定数)。
    fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm),
        }
    }

    /// `place` へ `value` を書く (レジスタなら命令の後の状態、メモリなら命令の書き込みを控える)。
    fn write(&mut self, width: Width, place: Place, value: Value) {
        match place {
            Place::Reg(reg) => self.set_part(reg, value),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.stage(width, addr, value);
            }
        }
    }

    /// 命令の書き込みを一つ控える。
    const fn stage(&mut self, width: Width, addr: Value, value: Value) {
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// ESP を 4 減らし、新しい ESP への `value` の書き込みを控える。
    fn push(&mut self, value: Value) {
        let esp = self.b.bin_c(Bin::Sub, self.next.get(Reg::Esp), 4);
        self.set_reg(Reg::Esp, esp);
        self.store = Some(Effect::Store { width: Width::W32, addr: esp, value });
    }

    /// 命令の後の ESP から読んだ値。ESP を 4 進める。
    fn pop(&mut self) -> Value {
        let esp = self.next.get(Reg::Esp);
        let value = self.b.load(Width::W32, esp);
        let after = self.b.bin_c(Bin::Add, esp, 4);
        self.set_reg(Reg::Esp, after);
        value
    }

    /// # 契約
    /// - 後: 参照実行器と同じ二項演算 `op`: STATUS のフラグを入れ、CMP 以外は結果を `dst` へ書く @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn alu(&mut self, op: Alu, width: Width, dst: Place, src: Operand) {
        let a = self.read(width, dst);
        let b = self.operand(width, src);
        let result = self.flags.alu(self.b, op, width, a, b);
        match op {
            Alu::Cmp => {}
            Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => self.write(width, dst, result),
        }
    }

    /// XADD: 足した値を宛先へ書き、宛先の前の値を源のレジスタへ置く (源と宛先が同じレジスタなら和が残る)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ XADD (フラグは ADD と同じ、源のレジスタを置いてから宛先を書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn xadd(&mut self, width: Width, dst: Place, src: RegRef) {
        let a = self.read(width, dst);
        let b = self.old_part(src);
        let sum = self.flags.add(self.b, width, a, b);
        self.set_part(src, a);
        self.write(width, dst, sum);
    }

    /// CMPXCHG: 累算器と宛先を比べ (フラグは CMP と同じ)、等しければ源を、違えば宛先の値をそのまま宛先へ書き
    /// (メモリなら必ず書く)、累算器を宛先の前の値にする。等しいときは累算器と前の値が同じなので、累算器へは
    /// どちらでも前の値を置けばよい。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ CMPXCHG (宛先へは必ず書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn cmpxchg(&mut self, width: Width, dst: Place, src: RegRef) {
        let acc = RegRef::accumulator(width);
        let expected = self.old_part(acc);
        let found = self.read(width, dst);
        self.flags.compare(self.b, width, expected, found);
        let equal = self.b.bin(Bin::Eq, expected, found);
        let replacement = self.old_part(src);
        let written = self.b.select(equal, replacement, found);
        self.set_part(acc, found);
        self.write(width, dst, written);
    }

    /// CMPXCHG8B: EDX:EAX と 64 ビットの宛先を比べ、等しければ ECX:EBX を、違えば宛先の値をそのまま宛先へ書き
    /// (必ず書く)、EDX:EAX を宛先の前の値にする (等しいときは同じ値)。変えるフラグは ZF だけ。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ CMPXCHG8B (宛先へは必ず書く) @test(cmpxchg8b_blocks_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn cmpxchg8b(&mut self, mem: MemRef) {
        let addr = self.address(self.old, mem);
        let [low, high] = self.quad(addr);
        let [eax, edx, ebx, ecx] = [Reg::Eax, Reg::Edx, Reg::Ebx, Reg::Ecx].map(|reg| self.old_part(RegRef::full(reg)));
        let low_equal = self.b.bin(Bin::Eq, low, eax);
        let high_equal = self.b.bin(Bin::Eq, high, edx);
        let equal = self.b.bin(Bin::And, low_equal, high_equal);
        let written = [self.b.select(equal, ebx, low), self.b.select(equal, ecx, high)];
        let zero_flag = self.b.bin_c(Bin::Shl, equal, Flags::ZF.trailing_zeros());
        self.flags.set(self.b, Flags::ZF, zero_flag);
        self.set_part(RegRef::full(Reg::Eax), low);
        self.set_part(RegRef::full(Reg::Edx), high);
        self.store = Some(Effect::StoreWide { addr, chunk: Chunk::Eight(written) });
    }

    /// # 契約
    /// - 後: 参照実行器と同じ単項演算 `op` (INC・DEC は CF を変えない、NOT はフラグを変えない) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn unary(&mut self, op: Unary, width: Width, dst: Place) {
        let a = self.read(width, dst);
        let result = self.flags.unary(self.b, op, width, a);
        self.write(width, dst, result);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ SHL・SHR・SAR。回数は 32 で割った余りで、0 ならフラグを変えない @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn shift(&mut self, op: Shift3, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let a = self.b.bin_c(Bin::And, a, width.mask());
        let result = match count {
            Count::Imm(imm) => {
                let count = u32::from(imm) % 32;
                if count == 0 {
                    a
                } else {
                    let count = self.b.c(count);
                    let (result, flags) = self.b.shift(op, width, a, count);
                    self.flags.set(self.b, Flags::STATUS, flags);
                    result
                }
            }
            Count::Cl => {
                let count = self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31);
                let (result, flags) = self.b.shift(op, width, a, count);
                self.flags.set_if_counted(self.b, Flags::STATUS, flags, count);
                result
            }
        };
        self.write(width, dst, result);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ ROL・ROR。回数は 32 で割った余りで、0 ならフラグを変えない。フラグは CF と OF だけを変える @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(rotates_match_the_reference_for_every_count)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn rotate(&mut self, left: bool, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let a = self.b.bin_c(Bin::And, a, width.mask());
        let count = match count {
            Count::Imm(imm) => self.b.c(u32::from(imm) % 32),
            Count::Cl => self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31),
        };
        let (result, flags) = self.b.rotate(left, width, a, count);
        self.flags.set_if_counted(self.b, Flags::CF | Flags::OF, flags, count);
        self.write(width, dst, result);
    }

    /// 分岐でない命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: 分岐でない命令 `op` を写して `true`。持ち上げない命令なら `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.flags
    fn body(&mut self, op: Op) -> bool {
        match op {
            Op::Alu { op, width, dst, src } => self.alu(op, width, dst, src),
            Op::Test { width, a, b } => {
                let a = self.read(width, a);
                let b = self.operand(width, b);
                self.flags.logic(self.b, Bin::And, width, a, b);
            }
            Op::Mov { width, dst, src } => {
                let value = self.operand(width, src);
                self.write(width, dst, value);
            }
            Op::MovExtend { signed, width: _, from, dst, src } => {
                let value = self.read(from, src);
                let value = if signed { self.b.sign_extend(from, value) } else { value };
                self.set_part(dst, value);
            }
            Op::Lea { dst, mem } => {
                let offset = self.offset(self.old, mem);
                self.set_part(dst, offset);
            }
            Op::Xchg { width, a, b } => {
                let value = self.read(width, a);
                let other = self.old_part(b);
                self.set_part(b, value);
                self.write(width, a, other);
            }
            Op::Xadd { width, dst, src } => self.xadd(width, dst, src),
            Op::Cmpxchg { width, dst, src } => self.cmpxchg(width, dst, src),
            Op::Cmpxchg8b { mem } => self.cmpxchg8b(mem),
            Op::Unary { op, width, dst } => self.unary(op, width, dst),
            Op::Sse(op) => return self.sse(op),
            Op::X87(op) => return self.x87(op, self.at, self.len),
            Op::Mmx(op) => return self.mmx(op, self.at, self.len),
            Op::Shift { op, width, dst, count } => {
                match op {
                    Shift::Rol => self.rotate(true, width, dst, count),
                    Shift::Ror => self.rotate(false, width, dst, count),
                    Shift::Rcl | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                        let Some(op) = shift3(op) else { return false };
                        self.shift(op, width, dst, count);
                    }
                }
            }
            Op::Setcc { cond, dst } => {
                let value = self.flags.cond(self.b, cond);
                self.write(Width::W8, dst, value);
            }
            Op::Cmov { cond, width, dst, src } => {
                let value = self.read(width, src);
                let holds = self.flags.cond(self.b, cond);
                let before = self.next.get(dst.reg);
                let moved = self.b.insert(before, dst.part, value);
                let chosen = self.b.select(holds, moved, before);
                self.set_reg(dst.reg, chosen);
            }
            Op::Push { src } => {
                let value = self.operand(Width::W32, src);
                self.push(value);
            }
            Op::Pop { dst } => {
                let value = self.pop();
                match dst {
                    Place::Reg(reg) => self.set_part(reg, value),
                    // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        let addr = self.address(self.next, mem);
                        self.stage(Width::W32, addr, value);
                    }
                }
            }
            Op::Leave => {
                self.set_reg(Reg::Esp, self.old.get(Reg::Ebp));
                let ebp = self.pop();
                self.set_reg(Reg::Ebp, ebp);
            }
            Op::Str { op, width, rep, seg, addr } => return self.string(op, width, rep, seg, addr),
            Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Bswap { .. }
            | Op::Nop
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::MulDiv { .. }
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::Pushad { .. }
            | Op::Popad { .. }
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Trap(_)
            | Op::Into
            | Op::Cpuid
            | Op::Rdtsc
            | Op::StoreSegment { .. }
            | Op::LoadSegment { .. }
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. } => return self.register_ops(op),
        }
        true
    }

}
