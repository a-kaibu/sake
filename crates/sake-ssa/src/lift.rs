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
use crate::ir::{Bin, Block, Effect, Input, Lazy, LazyKind, LazyOp, Node, State, Step, Stop, Value};
use crate::support::{Support, support};

mod control;
mod mmx;
mod sse;
mod x87;

pub use self::mmx::lifted as mmx_lifted;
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
        self.mmx |= matches!(op, Op::Mmx(_));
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

/// # 契約
/// - 拒む: 回転 (ROL・ROR・RCL・RCR) なら `None`
/// - 後: SHL・SHR・SAR の持ち上げるシフト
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
    lift_with(start, gate, limit, |eip| fetch_decode(bus, eip).ok())
}

/// メモリや実行器のない入力。先頭を `start` に置いた連続する命令バイトだけを読む。
///
/// # 契約
/// - 後: [`lift`] と同じ区切り・命令の意味。番地は 32 ビットで巡回し、入力の末尾を越える命令の前で止まる @test(byte_input_matches_the_lift_from_memory) @test(the_compiler_respects_gate_limit_and_wrapping_addresses)
#[must_use]
///
/// 篩型で絞らない: 番地は巡回し、切れ端はどの長さでも (get が範囲を確かめる)
#[flux_rs::spec(fn(u32, &[u8], Option<Gate>, BlockLimit) -> Block)]
pub fn lift_bytes(start: u32, bytes: &[u8], gate: Option<Gate>, limit: BlockLimit) -> Block {
    lift_with(start, gate, limit, |eip| {
        let offset = usize::try_from(eip.wrapping_sub(start)).ok()?;
        decode(bytes.get(offset..)?, eip).ok()
    })
}

/// # 契約
/// - 前: fetch は引数の番地の命令を解読し、読めないか解読できなければ None を返す
/// - 後: 上限 `limit`、境界、解読、持ち上げ、分岐の順で終端を判定し、命令ごとに statepoint を残す
///
/// 篩型で絞らない: 番地は巡回し、命令の読み出しはどの結果でも (読めなければ終端)
#[flux_rs::spec(fn<F>(u32, Option<Gate>, BlockLimit, F) -> Block)]
fn lift_with<F: FnMut(u32) -> Option<Inst>>(start: u32, gate: Option<Gate>, limit: BlockLimit, mut fetch: F) -> Block {
    let mut b = Builder::default();
    let (regs, flags) = b.entry();
    let fs = b.push(Node::Input(Input::FsBase));
    let gs = b.push(Node::Input(Input::GsBase));
    let mut lifter = Lifter { b, now: Regs { regs, flags }, fs, gs, steps: Vec::new(), lazy: None };
    let mut eip = start;
    let mut extent = Extent::default();
    let stop = loop {
        if limit.reached(lifter.steps.len()) {
            break Stop::Limit;
        }
        if !lifter.steps.is_empty() && gate.is_some_and(|gate| gate.contains(eip)) {
            break Stop::Gate;
        }
        let Some(inst) = fetch(eip) else { break Stop::Undecodable };
        let next = eip.wrapping_add(u32::from(inst.len));
        let reach = extent.take(inst.op);
        if let Reach::Before(stop) = reach {
            break stop;
        }
        if !lifter.instruction(inst.op, inst.atomicity, inst.len, next) {
            break Stop::Unlifted;
        }
        eip = next;
        if reach == Reach::Last {
            break Stop::Branch;
        }
    };
    Block { start, end: eip, nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// レジスタと EFLAGS の値。
#[derive(Clone, Copy, Debug)]
struct Regs {
    regs: [Value; 8],
    flags: Value,
}

impl Regs {
    /// # 契約
    /// - 後: レジスタ `reg` の値の置き場
    /// - 変える: self.regs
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

    /// # 契約
    /// - 後: レジスタ `reg` の値
    const fn get(mut self, reg: Reg) -> Value {
        *self.slot(reg)
    }
}

struct Lifter {
    b: Builder,
    now: Regs,
    fs: Value,
    gs: Value,
    steps: Vec<Step>,
    /// 今の EFLAGS (`now.flags`) の遅延した形 (あれば)。
    lazy: Option<Lazy>,
}

impl Lifter {
    /// 一つの命令を足す。持ち上げない命令なら、何も足さずに `false`。
    ///
    /// # 契約
    /// - 後: 命令 `op` (`len` バイト、次の命令は `next`) を写して一つの命令 (作用の範囲と命令の後の状態) を足し、`true`。持ち上げない命令か、値か作用の番号が 32 ビットに収まらなくなったなら、作った値と作用を全て戻して `false`
    /// - 変える: self.b, self.now, self.steps, self.lazy
    ///
    /// 篩型で絞らない: 長さと次の番地はどの値でも (32 ビットで巡回する)
    #[flux_rs::spec(fn(&mut Self, Op, Atomicity, u8, u32) -> bool)]
    fn instruction(&mut self, op: Op, atomicity: Atomicity, len: u8, next: u32) -> bool {
        let (nodes, effects) = (self.b.nodes.len(), self.b.effects.len());
        let Ok(first) = u32::try_from(effects) else { return false };
        let at = next.wrapping_sub(u32::from(len));
        let mut exec = Exec { b: &mut self.b, old: self.now, next: self.now, fs: self.fs, gs: self.gs, store: None, prior_lazy: self.lazy, lazy: None, at, len };
        let eip = match support(op) {
            Support::Branch => exec.branch(op, next),
            Support::Body => exec.body(op).then(|| exec.b.c(next)),
            Support::Stops(_) => None,
        };
        let (Some(eip), false) = (eip, exec.b.full) else {
            self.b.nodes.truncate(nodes);
            self.b.effects.truncate(effects);
            self.b.full = false;
            return false;
        };
        let after = exec.next;
        let written = exec.lazy;
        if let Some(store) = exec.store {
            self.b.effects.push(store);
        }
        let Ok(end) = u32::try_from(self.b.effects.len()) else {
            self.b.nodes.truncate(nodes);
            self.b.effects.truncate(effects);
            return false;
        };
        // EFLAGS を変えない命令は前の遅延した形を引き継ぐ。変えた命令は、最後に入れた値が遅延した形のときだけ
        // その形を持つ (他の式で入れ直したら持たない)。
        self.lazy = if after.flags == self.now.flags { self.lazy } else { written.filter(|(_, flags)| *flags == after.flags).map(|(lazy, _)| lazy) };
        self.now = after;
        self.steps.push(Step { first, end, after: State { regs: after.regs, flags: after.flags, eip }, atomicity, lazy: self.lazy });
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
    /// 命令より前の、old.flags と等価な遅延した形。
    prior_lazy: Option<Lazy>,
    /// 最後に遅延した形で入れた EFLAGS と、その値。
    lazy: Option<(Lazy, Value)>,
    /// 命令の番地。
    at: u32,
    /// 命令のバイト数。
    len: u8,
}



impl Exec<'_> {
    /// # 契約
    /// - 後: 命令の前のレジスタの部分 `at` の値 (上位は 0)
    /// - 変える: self.b
    fn old_part(&mut self, at: RegRef) -> Value {
        let reg = self.old.get(at.reg);
        self.b.extract(reg, at.part)
    }

    /// # 契約
    /// - 後: 命令の後のレジスタの部分 `at` を `value` にする (他の部分はそのまま)
    /// - 変える: self.b, self.next
    fn set_part(&mut self, at: RegRef, value: Value) {
        let reg = self.next.get(at.reg);
        let new = self.b.insert(reg, at.part, value);
        *self.next.slot(at.reg) = new;
    }

    /// # 契約
    /// - 後: 命令の後のレジスタ `reg` を `value` にする
    /// - 変える: self.next
    const fn set_reg(&mut self, reg: Reg, value: Value) {
        *self.next.slot(reg) = value;
    }

    /// セグメントの基底を足す前の実効アドレス (`regs` の値で)。
    ///
    /// # 契約
    /// - 後: レジスタ `regs` の値での `mem` の実効アドレス (セグメントの基底を足す前、番地の幅で回す)
    /// - 変える: self.b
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
    ///
    /// # 契約
    /// - 後: 32 ビットの番地なら `value`、16 ビットなら `value & 0xFFFF`
    /// - 変える: self.b
    fn wrap(&mut self, value: Value, addr: AddrSize) -> Value {
        match addr {
            AddrSize::A32 => value,
            AddrSize::A16 => self.b.bin_c(Bin::And, value, addr.mask()),
        }
    }

    /// # 契約
    /// - 後: セグメント `seg` の基底 (平らなら 0)
    /// - 変える: self.b
    fn segment(&mut self, seg: Seg) -> Value {
        match seg {
            Seg::Flat => self.b.c(0),
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        }
    }

    /// # 契約
    /// - 後: レジスタ `regs` の値での `mem` の番地 (セグメントの基底を足した後)
    /// - 変える: self.b
    fn address(&mut self, regs: Regs, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        let base = self.segment(mem.seg);
        self.b.bin(Bin::Add, base, offset)
    }

    /// # 契約
    /// - 後: 命令の前の状態から読んだ `place` の幅 `width` の値 (メモリなら読み出しの作用を足す)
    /// - 変える: self.b
    fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.old_part(reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.b.load(width, addr)
            }
        }
    }

    /// # 契約
    /// - 後: 相手 `operand` の値 (即値は定数)
    /// - 変える: self.b
    fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm),
        }
    }

    /// # 契約
    /// - 後: `place` へ `value` を書く (レジスタなら命令の後の状態、メモリなら命令の書き込みを控える)
    /// - 変える: self.b, self.next, self.store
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
    ///
    /// # 契約
    /// - 後: 命令の書き込み (幅 `width`、番地 `addr`、値 `value`) を控える (前の控えは置き換える)
    /// - 変える: self.store
    const fn stage(&mut self, width: Width, addr: Value, value: Value) {
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// STATUS のフラグを `value` にする。
    ///
    /// # 契約
    /// - 後: 命令の後の EFLAGS の `mask` のビットを `value` にする
    /// - 変える: self.b, self.next
    ///
    /// 篩型で絞らない: 覆うビットはどの並びでも (立たないビットはそのまま残る)
    #[flux_rs::spec(fn(&mut Self, u32, Value))]
    fn status(&mut self, mask: u32, value: Value) {
        self.next.flags = self.b.with(self.next.flags, mask, value);
    }

    /// STATUS のフラグを `value` にし、その EFLAGS が遅延した形 `op` (引数 `a`・`b`) でも表せることを覚える。
    /// `value` は `op` の参照実行器の alu と同じ式で作った値 (試験 lazy_flags_describe_the_statepoints が確かめる)。
    ///
    /// # 契約
    /// - 前: `value` は `op` の a・b の状態フラグの式 (Builder の add・sub・logic) @caller
    /// - 後: 命令の後の EFLAGS の op.defines() のビットを `value` にし、遅延した形を覚える @test(lazy_flags_describe_the_statepoints)
    /// - 変える: self.b, self.lazy, self.next
    fn status_lazy(&mut self, op: LazyOp, a: Value, b: Value, value: Value) {
        // 演算が決めるビットは apply が作り直すので、前の EFLAGS はそのビットを落とした値にする (簡約が前の
        // 演算のフラグの式から決めないビットだけを残す: INC・DEC の前の ADD なら CF だけ)。
        let prior = self.b.bin_c(Bin::And, self.next.flags, !op.defines());
        self.status(op.defines(), value);
        self.lazy = Some((Lazy { op, a, b, prior }, self.next.flags));
    }

    /// # 契約
    /// - 後: 命令の前の CF (0 か 1)
    /// - 変える: self.b
    fn carry(&mut self) -> Value {
        self.b.flag(self.old.flags, Flags::CF)
    }

    /// # 契約
    /// - 後: ESP を 4 減らし、新しい ESP への `value` の書き込みを控える
    /// - 変える: self.b, self.next, self.store
    fn push(&mut self, value: Value) {
        let esp = self.b.bin_c(Bin::Sub, self.next.get(Reg::Esp), 4);
        self.set_reg(Reg::Esp, esp);
        self.store = Some(Effect::Store { width: Width::W32, addr: esp, value });
    }

    /// # 契約
    /// - 後: 命令の後の ESP から読んだ値。ESP を 4 進める
    /// - 変える: self.b, self.next
    fn pop(&mut self) -> Value {
        let esp = self.next.get(Reg::Esp);
        let value = self.b.load(Width::W32, esp);
        let after = self.b.bin_c(Bin::Add, esp, 4);
        self.set_reg(Reg::Esp, after);
        value
    }

    /// # 契約
    /// - 後: 条件 `cond` が命令の前の EFLAGS で成り立つか (0 か 1)
    /// - 変える: self.b
    fn cond(&mut self, cond: sake_cpu::alu::Cond) -> Value {
        if let Some(lazy) = self.prior_lazy
            && let Some(predicate) = self.b.sub_predicate(cond, lazy)
        {
            return predicate;
        }
        self.b.cond(cond, self.old.flags)
    }

    /// # 契約
    /// - 後: 参照実行器と同じ二項演算 `op`: STATUS のフラグを入れ、CMP 以外は結果を `dst` へ書く @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.lazy
    fn alu(&mut self, op: Alu, width: Width, dst: Place, src: Operand) {
        let a = self.read(width, dst);
        let b = self.operand(width, src);
        let zero = self.b.c(0);
        let lazy = |kind| LazyOp { kind, width, keeps_carry: false };
        let result = match op {
            Alu::Add => {
                let (result, flags) = self.b.add(width, a, b, zero);
                self.status_lazy(lazy(LazyKind::Add), a, b, flags);
                result
            }
            Alu::Adc => {
                let carry = self.carry();
                let (result, flags) = self.b.add(width, a, b, carry);
                self.status(Flags::STATUS, flags);
                result
            }
            Alu::Sub | Alu::Cmp => {
                let (result, flags) = self.b.sub(width, a, b, zero);
                self.status_lazy(lazy(LazyKind::Sub), a, b, flags);
                result
            }
            Alu::Sbb => {
                let carry = self.carry();
                let (result, flags) = self.b.sub(width, a, b, carry);
                self.status(Flags::STATUS, flags);
                result
            }
            Alu::And | Alu::Or | Alu::Xor => {
                let bin = match op {
                    Alu::And => Bin::And,
                    Alu::Or => Bin::Or,
                    Alu::Xor | Alu::Add | Alu::Adc | Alu::Sub | Alu::Cmp | Alu::Sbb => Bin::Xor,
                };
                let raw = self.b.bin(bin, a, b);
                let (result, flags) = self.b.logic(width, raw);
                self.status_lazy(lazy(LazyKind::Logic), raw, zero, flags);
                result
            }
        };
        match op {
            Alu::Cmp => {}
            Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => self.write(width, dst, result),
        }
    }

    /// XADD: 足した値を宛先へ書き、宛先の前の値を源のレジスタへ置く (源と宛先が同じレジスタなら和が残る)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ XADD (フラグは ADD と同じ、源のレジスタを置いてから宛先を書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.lazy
    fn xadd(&mut self, width: Width, dst: Place, src: RegRef) {
        let a = self.read(width, dst);
        let b = self.old_part(src);
        let zero = self.b.c(0);
        let (sum, flags) = self.b.add(width, a, b, zero);
        self.status_lazy(LazyOp { kind: LazyKind::Add, width, keeps_carry: false }, a, b, flags);
        self.set_part(src, a);
        self.write(width, dst, sum);
    }

    /// CMPXCHG: 累算器と宛先を比べ (フラグは CMP と同じ)、等しければ源を、違えば宛先の値をそのまま宛先へ書き
    /// (メモリなら必ず書く)、累算器を宛先の前の値にする。等しいときは累算器と前の値が同じなので、累算器へは
    /// どちらでも前の値を置けばよい。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ CMPXCHG (宛先へは必ず書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.lazy
    fn cmpxchg(&mut self, width: Width, dst: Place, src: RegRef) {
        let acc = RegRef::accumulator(width);
        let expected = self.old_part(acc);
        let found = self.read(width, dst);
        let zero = self.b.c(0);
        let (_, flags) = self.b.sub(width, expected, found, zero);
        self.status_lazy(LazyOp { kind: LazyKind::Sub, width, keeps_carry: false }, expected, found, flags);
        let equal = self.b.bin(Bin::Eq, expected, found);
        let replacement = self.old_part(src);
        let written = self.b.select(equal, replacement, found);
        self.set_part(acc, found);
        self.write(width, dst, written);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ単項演算 `op` (INC・DEC は CF を変えない、NOT はフラグを変えない) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.lazy
    fn unary(&mut self, op: Unary, width: Width, dst: Place) {
        let a = self.read(width, dst);
        let zero = self.b.c(0);
        let one = self.b.c(1);
        let result = match op {
            Unary::Inc | Unary::Dec => {
                let (kind, (result, flags)) = match op {
                    Unary::Inc => (LazyKind::Add, self.b.add(width, a, one, zero)),
                    Unary::Dec | Unary::Not | Unary::Neg => (LazyKind::Sub, self.b.sub(width, a, one, zero)),
                };
                self.status_lazy(LazyOp { kind, width, keeps_carry: true }, a, one, flags);
                result
            }
            Unary::Neg => {
                let (result, flags) = self.b.sub(width, zero, a, zero);
                self.status_lazy(LazyOp { kind: LazyKind::Sub, width, keeps_carry: false }, zero, a, flags);
                result
            }
            Unary::Not => {
                let inverted = self.b.bin_c(Bin::Xor, a, u32::MAX);
                self.b.bin_c(Bin::And, inverted, width.mask())
            }
        };
        self.write(width, dst, result);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ SHL・SHR・SAR。回数は 32 で割った余りで、0 ならフラグを変えない @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store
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
                    self.status(Flags::STATUS, flags);
                    result
                }
            }
            Count::Cl => {
                let count = self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31);
                let (result, flags) = self.b.shift(op, width, a, count);
                let before = self.next.flags;
                self.status(Flags::STATUS, flags);
                // 回数が 0 ならフラグは変わらない (結果は a のまま)。
                let zero = self.b.c(0);
                let none = self.b.bin(Bin::Eq, count, zero);
                self.next.flags = self.b.select(none, before, self.next.flags);
                result
            }
        };
        self.write(width, dst, result);
    }

    /// 分岐でない命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: 分岐でない命令 `op` を写して `true`。持ち上げない命令なら `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store, self.lazy
    fn body(&mut self, op: Op) -> bool {
        match op {
            Op::Alu { op, width, dst, src } => self.alu(op, width, dst, src),
            Op::Test { width, a, b } => {
                let a = self.read(width, a);
                let b = self.operand(width, b);
                let raw = self.b.bin(Bin::And, a, b);
                let (_, flags) = self.b.logic(width, raw);
                let zero = self.b.c(0);
                self.status_lazy(LazyOp { kind: LazyKind::Logic, width, keeps_carry: false }, raw, zero, flags);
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
            Op::Unary { op, width, dst } => self.unary(op, width, dst),
            Op::Sse(op) => return self.sse(op),
            Op::X87(op) => return self.x87(op, self.at, self.len),
            Op::Mmx(op) => return self.mmx(op, self.at, self.len),
            Op::Shift { op, width, dst, count } => {
                let Some(op) = shift3(op) else { return false };
                self.shift(op, width, dst, count);
            }
            Op::Setcc { cond, dst } => {
                let value = self.cond(cond);
                self.write(Width::W8, dst, value);
            }
            Op::Cmov { cond, width, dst, src } => {
                let value = self.read(width, src);
                let holds = self.cond(cond);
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
            | Op::Pushad
            | Op::Popad
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Str { .. }
            | Op::Trap(_)
            | Op::Into
            | Op::CmpxchgPair { .. }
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
