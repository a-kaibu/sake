//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。
//!
//! # 契約
//!
//! - 一つの命令 (文字列命令では一回の繰り返し) は、完了するか、状態を何も変えないかの
//!   どちらかである。fault を返したとき、CPU の状態とメモリは命令の前のままである。
//!   例外は三つで、実 CPU と同じ。CALL の分岐先が正準でないときは、戻る番地を積んでから分岐の例外になる (レジスタは変わらない)。
//!   隠していない SSE の例外 (#XM) では、MXCSR のフラグが立つ。MMX の命令は、#XM か書き込みの失敗で止まっても、x87 から
//!   MMX の状態への移り (TOP と空きの印) の一部を残す。
//! - 一つの命令がメモリの値を変えるのは一度だけで、他の全ての読み出しと計算の後である。
//!   実行の本体 ([`Ctx`]) は値を変えられず、書き込みは値 ([`Store`]) として返す。x87 と MMX の命令の書き込みは、同じ約束を守る
//!   sake-cpu の実行器が、FXSAVE の書き込みは [`Ctx`] が、本体の最後の作用として行う。
//! - 実行量の単位は命令一つ (文字列命令では繰り返し一回)。
//! - 正準でない番地は [`Bus`] へ渡らず、CPU の例外 ([`Trap::Protection`]・[`Trap::Stack`]) になる。

use sake_cpu::Flags;
use sake_cpu::alu::Update;
use sake_isa::{Access, Addr64, Bus, Gate, MemFault, Interpreted};

use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::{Base, Count, Inst, MemRef, Op, Place, Seg, Target, Trap, Value};
use crate::state::{Cpu, Reg, Width, canonical};

pub mod cpuid;
mod execute;
mod mmx;
mod narrow;
mod ops;
mod sse;
mod x87;

/// 実行器が扱わない命令に当たったときの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// 命令の番地。
    pub rip: u64,
    /// 命令の先頭から読めたバイト列。
    pub bytes: [u8; 15],
    /// `bytes` のうち読めた数。
    pub len: u8,
}

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 実行量を使い切った。
    Budget,
    /// RIP が境界の範囲 ([`Gate`]) に入った。値はその番地。
    Gate(Addr64),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault<Addr64>),
    /// CPU の例外、またはソフトウェア割り込み。
    Trap(Trap),
    /// SYSCALL。命令は完了している: RCX は次の命令の番地、R11 は RFLAGS、RIP は次の命令を指す。答えを RAX に書いて
    /// 続ければ、OS が SYSRET で戻ったのと同じ状態になる。
    Syscall,
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のままである。
    Unsupported(Unsupported),
    /// RDTSC (2 バイト) に当たった。時計は実行器の外にあるので、状態は命令の前のままで、実行の統括が EDX:EAX を書いて
    /// RIP を 2 進める。
    TimeStamp,
}

/// [`run`] の結果。
pub type Ran = sake_isa::Ran<Exit>;

/// 完了した一つの命令についての情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// この命令が書いたフラグのうち、仕様が値を定めていないビット。
    pub undefined: u32,
}

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
struct Store {
    addr: Addr64,
    /// 小さい順の値。
    bytes: [u8; 16],
    /// 書くバイト数。
    len: usize,
}

/// 命令の後に起こすトラップと、書き込み。
#[derive(Clone, Copy, Debug)]
struct Done {
    store: Option<Store>,
    after: Option<Exit>,
}

impl Done {
    const NOTHING: Done = Done { store: None, after: None };

    /// # 契約
    /// - 後: 書き込み `store` だけをして、後のトラップの無い完了
    const fn store(store: Option<Store>) -> Done {
        Done { store, after: None }
    }

    /// # 契約
    /// - 後: 書き込み無しで命令を完了してから `exit` で止まる完了
    const fn after(exit: Exit) -> Done {
        Done { store: None, after: Some(exit) }
    }
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`next` は命令の後の状態になる写し。
struct Ctx<'a, B> {
    old: &'a Cpu,
    next: Cpu,
    bus: &'a mut B,
    undefined: u32,
    /// 命令がメモリのオペランドを読んで書き戻すか ([`Op::writes_back_memory`])。
    updates: bool,
}

/// 命令がメモリに触れる範囲の種類 (正準でない番地の例外を決める)。
#[derive(Clone, Copy)]
enum Segment {
    /// データ (#GP)。
    Data,
    /// スタック (#SS)。
    Stack,
}

/// `addr` から `len` バイトが全て正準の番地にあることを確かめる。
///
/// # 契約
/// - 拒む: 最初か最後のバイトの番地が正準でなければ、データなら `Trap(Protection)`、スタックなら `Trap(Stack)`
/// - 後: `addr` を番地の型にしたもの
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(u64, u8, Segment) -> Result<Addr64, Exit>)]
fn reach(addr: u64, len: u8, segment: Segment) -> Result<Addr64, Exit> {
    let last = addr.wrapping_add(u64::from(len)).wrapping_sub(1);
    if canonical(addr) && canonical(last) {
        return Ok(Addr64::new(addr));
    }
    Err(Exit::Trap(match segment {
        Segment::Data => Trap::Protection,
        Segment::Stack => Trap::Stack,
    }))
}

/// `at` からの `bytes` のバイトを読み、`access` が書き込みなら同じ値を書いて、ページごとに順に触れられることを確かめる。
///
/// # 契約
/// - 前: `at` から `bytes` の長さ (1 ページまで) が全て正準の番地にある @caller
/// - 拒む: 触れられなければ、触れられない最初のページの `Fault`
/// - 後: `bytes` は読んだ値。ゲストのメモリの中身は変わらない @test(random_instructions_match_the_cpu)
/// - 変える: bus
/// - 失敗: 変えうる bus — 前のページの分は読み終えている。Bus の実装は失敗の理由を控えてよい
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(&mut B, Addr64, &mut [u8], Access) -> Result<(), Exit>)]
fn touch<B: Bus<Addr64>>(bus: &mut B, at: Addr64, bytes: &mut [u8], access: Access) -> Result<(), Exit> {
    let start = at.get();
    // このページに残るバイト数。
    let [low, high, ..] = start.to_le_bytes();
    let left = usize::from((u16::from_le_bytes([low, high]) & 0xFFF) ^ 0xFFF).saturating_add(1);
    let len = bytes.len();
    let (near, far) = bytes.split_at_mut(left.min(len));
    for (at, part) in [(start, near), ((start | 0xFFF).wrapping_add(1), far)] {
        if part.is_empty() {
            continue;
        }
        let at = Addr64::new(at);
        let write = access == Access::Write;
        bus.load(at, part).map_err(|fault| Exit::Fault(if write { fault.of_update() } else { fault }))?;
        if write {
            bus.store(at, part).map_err(Exit::Fault)?;
        }
    }
    Ok(())
}

/// セグメントの基底を足す前の実効アドレス。
///
/// # 契約
/// - 後: 基準 + 添字 × 2^scale + 変位 (番地の幅で回る)。RIP 相対の基準は次の命令の番地 `next`
///
/// 篩型で絞らない: 番地は 2 の冪で回る算術の全てのビットの並び
#[flux_rs::spec(fn(&Cpu, u64, MemRef) -> u64)]
fn offset_of(cpu: &Cpu, next: u64, mem: MemRef) -> u64 {
    let base = match mem.base {
        Base::None => 0,
        Base::Reg(reg) => cpu.reg(reg),
        Base::Rip => next,
    };
    let index = mem.index.map_or(0, |(reg, scale)| cpu.reg(reg).wrapping_shl(u32::from(scale)));
    base.wrapping_add(index).wrapping_add(mem.disp) & mem.addr.width().mask()
}

/// # 契約
/// - 後: セグメント `seg` の基底 (平らなら 0、FS・GS はその基底)
///
/// 篩型で絞らない: 基底は全てのビットの並び
#[flux_rs::spec(fn(&Cpu, Seg) -> u64)]
const fn segment_base(cpu: &Cpu, seg: Seg) -> u64 {
    match seg {
        Seg::Flat => 0,
        Seg::Fs => cpu.fs_base,
        Seg::Gs => cpu.gs_base,
    }
}

/// 正準かを確かめる前の、メモリのオペランドの番地。
///
/// # 契約
/// - 後: セグメントの基底 + 実効アドレス (2^64 で回る)
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(&Cpu, u64, MemRef) -> u64)]
fn linear(cpu: &Cpu, next: u64, mem: MemRef) -> u64 {
    segment_base(cpu, mem.seg).wrapping_add(offset_of(cpu, next, mem))
}

/// メモリのオペランドの `len` バイトの番地。
///
/// # 契約
/// - 拒む: 正準でなければ `Trap(Protection)`。FS・GS を付けずに RSP・RBP を基準にしていれば `Trap(Stack)`
/// - 後: セグメントの基底 + 実効アドレス
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(&Cpu, u64, MemRef, u8) -> Result<Addr64, Exit>)]
fn address_of(cpu: &Cpu, next: u64, mem: MemRef, len: u8) -> Result<Addr64, Exit> {
    reach(linear(cpu, next, mem), len, segment_of(mem))
}

/// # 契約
/// - 後: FS・GS を付けずに RSP・RBP を基準にしていればスタック、でなければデータ
const fn segment_of(mem: MemRef) -> Segment {
    match (mem.seg, mem.base) {
        (Seg::Flat, Base::Reg(Reg::Rsp | Reg::Rbp)) => Segment::Stack,
        _ => Segment::Data,
    }
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 命令のメモリの読み出しは全てここを通る。
    ///
    /// CPU は、書き戻す命令の読み出しで書き込みの許しも調べる。だから二つの頁に跨り、読むだけの頁の次の頁が無いときは、
    /// 次の頁でなく、読むだけの頁への書き込みの失敗を報せる。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Fault`。書き戻す命令で、読めた前の部分に書けなければ、その書き込みの失敗 @test(random_instructions_match_the_cpu)
    /// - 後: `out` に `addr` からの値
    /// - 変える: self.bus, out
    /// - 失敗: 変えうる self.bus, out — Bus の実装は失敗の理由を控えてよい。ゲストのメモリは、書けるかを確かめるために同じ値を書くことがあるが、値は変わらない
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), Exit>)]
    fn load_bytes(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), Exit> {
        let Err(fault) = self.bus.load(addr, out) else { return Ok(()) };
        if self.updates
            && fault.addr != addr
            && let Ok(before) = usize::try_from(fault.addr.get().wrapping_sub(addr.get()))
            && let Some(front) = out.get_mut(..before)
        {
            self.bus.load(addr, front).map_err(Exit::Fault)?;
            self.bus.store(addr, front).map_err(Exit::Fault)?;
        }
        Err(Exit::Fault(fault))
    }

    /// # 契約
    /// - 拒む: 読めなければ `Fault`
    /// - 後: `addr` からの幅 `width` の値 (小さい順)
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 値と番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, Addr64) -> Result<u64, Exit>)]
    fn load(&mut self, width: Width, addr: Addr64) -> Result<u64, Exit> {
        let mut bytes = [0; 8];
        let out = match width {
            Width::W8 => &mut bytes[..1],
            Width::W16 => &mut bytes[..2],
            Width::W32 => &mut bytes[..4],
            Width::W64 => &mut bytes[..],
        };
        self.load_bytes(addr, out)?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// # 契約
    /// - 拒む: 正準でなければ [`address_of`] の例外、読めなければ `Fault`
    /// - 後: 命令の前の状態での、オペランド `mem` の幅 `width` の値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, MemRef) -> Result<u64, Exit>)]
    fn load_at(&mut self, width: Width, mem: MemRef) -> Result<u64, Exit> {
        let addr = address_of(self.old, self.next.rip, mem, width.bytes())?;
        self.load(width, addr)
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ [`Ctx::load_at`] と同じ
    /// - 後: 命令の前の状態での、場所 `place` の幅 `width` の値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u64, Exit>)]
    fn read(&mut self, width: Width, place: Place) -> Result<u64, Exit> {
        match place {
            Place::Reg(reg) => Ok(self.old.part(width, reg)),
            Place::Mem(mem) => self.load_at(width, mem),
        }
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ [`Ctx::load_at`] と同じ
    /// - 後: 即値ならその値を幅で切ったもの、場所ならその幅 `width` の値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, Value) -> Result<u64, Exit>)]
    fn value(&mut self, width: Width, value: Value) -> Result<u64, Exit> {
        match value {
            Value::Place(place) => self.read(width, place),
            Value::Imm(imm) => Ok(imm & width.mask()),
        }
    }

    /// 場所へ書く。レジスタなら `next` を変え、メモリなら書き込みを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの番地が正準でなければ [`address_of`] の例外
    /// - 後: メモリなら、命令の前の状態で求めた番地へ幅 `width` の `value` を書く書き込み。レジスタへ書いたときは `None`
    /// - 変える: self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, Place, u64) -> Result<Option<Store>, Exit>)]
    fn write(&mut self, width: Width, place: Place, value: u64) -> Result<Option<Store>, Exit> {
        match place {
            Place::Reg(reg) => {
                self.next.set_part(width, reg, value);
                Ok(None)
            }
            Place::Mem(mem) => Ok(Some(Store::value(address_of(self.old, self.next.rip, mem, width.bytes())?, width, value))),
        }
    }

    /// 書いた値だけで終わる命令の完了。
    ///
    /// # 契約
    /// - 拒む: [`Ctx::write`] と同じ
    /// - 後: `place` へ幅 `width` の `value` を書く完了
    /// - 変える: self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, Place, u64) -> Result<Done, Exit>)]
    fn put(&mut self, width: Width, place: Place, value: u64) -> Result<Done, Exit> {
        Ok(Done::store(self.write(width, place, value)?))
    }

    /// # 契約
    /// - 後: 命令の後のフラグに `update` を適用し、未定義のビットを加えた
    /// - 変える: self.next, self.undefined
    const fn flags(&mut self, update: Update) {
        self.next.flags = update.apply(self.next.flags);
        self.undefined |= update.undefined();
    }

    /// # 契約
    /// - 後: 命令の前の CF
    const fn carry(&self) -> bool {
        self.old.flags.any(Flags::CF)
    }

    /// スタックへ積む書き込みを作り、RSP を進める。
    ///
    /// # 契約
    /// - 拒む: 積む番地が正準でなければ `Trap(Stack)`
    /// - 後: RSP を幅のバイト数だけ減らし、新しい RSP へ `value` を書く書き込み
    /// - 変える: self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: スタックの番地は 2^64 で回る算術の全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width, u64) -> Result<Store, Exit>)]
    fn push(&mut self, width: Width, value: u64) -> Result<Store, Exit> {
        let rsp = self.next.reg(Reg::Rsp).wrapping_sub(u64::from(width.bytes()));
        let addr = reach(rsp, width.bytes(), Segment::Stack)?;
        self.next.set_reg(Reg::Rsp, rsp);
        Ok(Store::value(addr, width, value))
    }

    /// スタックから下ろし、RSP を進める。
    ///
    /// # 契約
    /// - 拒む: スタックの先頭の番地が正準でなければ `Trap(Stack)`、読めなければ `Fault`
    /// - 後: スタックの先頭の幅 `width` の値を返し、RSP を幅のバイト数だけ増やした
    /// - 変える: self.bus, self.next
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 値は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Width) -> Result<u64, Exit>)]
    fn pop(&mut self, width: Width) -> Result<u64, Exit> {
        let rsp = self.next.reg(Reg::Rsp);
        let value = self.load(width, reach(rsp, width.bytes(), Segment::Stack)?)?;
        self.next.set_reg(Reg::Rsp, rsp.wrapping_add(u64::from(width.bytes())));
        Ok(value)
    }

    /// # 契約
    /// - 後: 即値の回数か、命令の前の CL (8 ビット)
    ///
    /// 篩型で絞らない: 回数は演算の側が剰余で切る
    #[flux_rs::spec(fn(&Self, Count) -> u32)]
    fn count(&self, count: Count) -> u32 {
        match count {
            Count::Imm(imm) => u32::from(imm),
            Count::Cl => {
                let [cl, ..] = self.old.reg(Reg::Rcx).to_le_bytes();
                u32::from(cl)
            }
        }
    }

    /// # 契約
    /// - 拒む: 間接の分岐先を読めなければ [`Ctx::load_at`] と同じ
    /// - 後: 分岐先の番地
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, Target) -> Result<u64, Exit>)]
    fn target(&mut self, target: Target) -> Result<u64, Exit> {
        match target {
            Target::Direct(addr) => Ok(addr),
            Target::Indirect(place) => self.read(Width::W64, place),
        }
    }

    /// 次に実行する番地を `target` にする。
    ///
    /// # 契約
    /// - 拒む: 正準でなければ `Trap(Protection)` (分岐の命令が起こす)
    /// - 後: 命令の後の RIP が `target`
    /// - 変える: self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), Exit>)]
    const fn jump(&mut self, target: u64) -> Result<(), Exit> {
        if !canonical(target) {
            return Err(Exit::Trap(Trap::Protection));
        }
        self.next.rip = target;
        Ok(())
    }
}

impl Store {
    /// # 契約
    /// - 後: `addr` へ幅 `width` の `value` (小さい順) を書く書き込み
    ///
    /// 篩型で絞らない: 値と番地は全てのビットの並び
    #[flux_rs::spec(fn(Addr64, Width, u64) -> Store)]
    fn value(addr: Addr64, width: Width, value: u64) -> Store {
        Store::wide(addr, u128::from(value), width.bytes())
    }

    /// # 契約
    /// - 後: `addr` へ `value` の下の `len` バイト (小さい順) を書く書き込み
    ///
    /// 篩型で絞らない: 値と番地は全てのビットの並びで、長さは書くときに 16 で切る
    #[flux_rs::spec(fn(Addr64, u128, u8) -> Store)]
    fn wide(addr: Addr64, value: u128, len: u8) -> Store {
        Store { addr, bytes: value.to_le_bytes(), len: usize::from(len) }
    }

    /// # 契約
    /// - 拒む: 書けなければ `Fault`
    /// - 後: `addr` から `bytes` の先頭の `len` バイトを書いた
    /// - 変える: bus
    /// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    fn write<B: Bus<Addr64>>(&self, bus: &mut B) -> Result<(), Exit> {
        bus.store(self.addr, self.bytes.get(..self.len).unwrap_or(&self.bytes)).map_err(Exit::Fault)
    }
}

/// RIP の命令を、読める範囲で読む。読めた数と、途中で止まったならその理由を返す。
///
/// # 契約
/// - 後: `rip` から読めた最大 15 バイト、その数、途中で読めなくなったならその理由 (正準でない番地に届けば `Trap(Protection)`)
/// - 変える: bus
///
/// 篩型で絞らない: 読めた数は 15 以下だが、繰り返しで数えるので篩型の検査器は追えない
#[flux_rs::spec(fn(&mut B, u64) -> ([u8; 15], u8, Option<Exit>))]
fn fetch<B: Bus<Addr64>>(bus: &mut B, rip: u64) -> ([u8; 15], u8, Option<Exit>) {
    let mut bytes = [0; 15];
    if let Ok(addr) = reach(rip, MAX_LEN, Segment::Data)
        && bus.fetch(addr, &mut bytes) == Ok(())
    {
        return (bytes, MAX_LEN, None);
    }
    // 命令が読める範囲の終わり近くにある。一バイトずつ、読めるところまで読む。
    let mut len = 0u8;
    for byte in &mut bytes {
        let read = match reach(rip.wrapping_add(u64::from(len)), 1, Segment::Data) {
            Ok(addr) => bus.fetch(addr, core::slice::from_mut(byte)).map_err(Exit::Fault),
            Err(exit) => Err(exit),
        };
        if let Err(exit) = read {
            return (bytes, len, Some(exit));
        }
        len = len.wrapping_add(1);
    }
    (bytes, len, None)
}

/// `rip` の命令を読んで解読する。読めない・解読できないなら、その命令を実行したときの止まる理由 (状態は変えない) を返す。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`、15 バイトを超えれば `Trap(TooLong)`、扱わない命令は `Unsupported`、定義されていない命令は `Trap(InvalidOpcode)`
/// - 後: `rip` の命令の解読 @test(sake-x64::exec contract::unsupported_and_undefined_instructions_are_different) @test(sake-x64::exec contract::an_instruction_longer_than_fifteen_bytes_is_refused)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない) @test(sake-x64::exec contract::fetching_past_the_end_of_memory_faults_as_execute)
///
/// 篩型で絞らない: 番地は全ての値を受け付け、戻り値は命令
#[flux_rs::spec(fn(&mut B, u64) -> Result<Inst, Exit>)]
pub fn fetch_decode<B: Bus<Addr64>>(bus: &mut B, rip: u64) -> Result<Inst, Exit> {
    let (bytes, len, stopped) = fetch(bus, rip);
    match decode(bytes.get(..usize::from(len)).unwrap_or(&bytes), rip) {
        Ok(inst) => Ok(inst),
        // 15 バイト読めていれば `Short` にはならない。読めなかった理由が必ずある。
        Err(DecodeError::Short) => Err(stopped.unwrap_or(Exit::Trap(Trap::TooLong))),
        Err(DecodeError::Unsupported) => Err(Exit::Unsupported(Unsupported { rip, bytes, len })),
        Err(DecodeError::Invalid) => Err(Exit::Trap(Trap::InvalidOpcode)),
        Err(DecodeError::TooLong) => Err(Exit::Trap(Trap::TooLong)),
    }
}

/// 命令を一つ実行する。
///
/// # 契約
/// - 拒む: 止まる理由 (fault、扱わない命令、CPU の例外、ソフトウェア割り込み、SYSCALL、一命令ごとのトラップ)
/// - 後: 命令を一つ (文字列命令では一回の繰り返し) 実行し、書き込みは他の全ての読み出しの後に一度だけ行い、未定義にしたフラグのビットを返す @test(random_instructions_match_the_cpu) @test(sake-x64::exec contract::a_rep_instruction_runs_one_element_per_step)
/// - 変える: bus, cpu
/// - 失敗: 変えうる cpu, bus — [`completed`] が 1 の理由 (INT3・INT n・SYSCALL・一命令ごとのトラップ) では命令は完了して状態とメモリを書く。CALL の分岐先が正準でないときは戻る番地だけを、#XM では MXCSR のフラグを、MMX の命令は x87 から MMX の状態への移りを書く。他では何も変えない @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
pub fn step<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B) -> Result<Stepped, Exit> {
    let inst = fetch_decode(bus, cpu.rip)?;
    step_inst(cpu, bus, inst)
}

/// 解読した命令 `inst` を今の RIP の命令として一つ実行する ([`step`] と同じ意味。命令のバイトは読まない)。
///
/// # 契約
/// - 拒む: [`step`] と同じ (読めない・解読できない命令を除く)
/// - 後: [`step`] と同じ。次の RIP は今の RIP に `inst.len` を足した値 @test(random_instructions_match_the_cpu)
/// - 変える: bus, cpu
/// - 失敗: 変えうる cpu, bus — [`step`] と同じ @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
pub fn step_inst<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Inst) -> Result<Stepped, Exit> {
    let single_step = cpu.flags.any(Flags::TF);
    let mut next = *cpu;
    next.rip = cpu.rip.wrapping_add(u64::from(inst.len));
    let mut ctx = Ctx { old: cpu, next, bus, undefined: 0, updates: inst.op.writes_back_memory() };
    let done = ctx.execute(inst.op);
    let (next, undefined) = (ctx.next, ctx.undefined);
    if done.is_err() {
        // 命令が止まっても残るのは、MXCSR のフラグと、x87 から MMX の状態への移りだけ。
        (cpu.mxcsr, cpu.fpu) = (next.mxcsr, next.fpu);
    }
    let done = done.map_err(|exit| reported(inst.op, exit))?;
    if let Some(store) = done.store {
        store.write(bus)?;
    }
    if let Some(exit) = done.after {
        // 完了しない理由 (積んだ後の CALL の分岐の例外) では、レジスタは命令の前のまま。
        if completed(exit) != 0 {
            *cpu = next;
        }
        return Err(exit);
    }
    *cpu = next;
    if single_step {
        return Err(Exit::Trap(Trap::SingleStep));
    }
    Ok(Stepped { undefined })
}

/// # 契約
/// - 後: メモリアクセスの失敗なら命令 `op` が報せる形 ([`Op::reported`])、他はそのまま
fn reported(op: Op, exit: Exit) -> Exit {
    match exit {
        Exit::Fault(fault) => Exit::Fault(op.reported(fault)),
        Exit::Budget | Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp => exit,
    }
}

/// [`step`] が `exit` で止まったとき、その命令を完了した数に数えるか。
///
/// # 契約
/// - 後: 命令を完了してから止まったなら 1、命令の前の状態のまま止まったなら 0 @flux @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
#[must_use]
#[flux_rs::spec(fn(Exit) -> u64{v: v <= 1})]
pub const fn completed(exit: Exit) -> u64 {
    match exit {
        Exit::Syscall | Exit::Trap(Trap::Breakpoint | Trap::Interrupt(_) | Trap::SingleStep) => 1,
        Exit::Trap(Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Stack | Trap::SimdError(_) | Trap::FloatError(_))
        | Exit::Budget
        | Exit::Gate(_)
        | Exit::Fault(_)
        | Exit::Unsupported(_)
        | Exit::TimeStamp => 0,
    }
}

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
///
/// `gate` があれば、RIP がその範囲に入った時点で、その命令を読まずに止まる。
///
/// # 契約
/// - 後: 境界 `gate` に入るか (その命令を読まずに)、`budget` 個の命令を完了するか、命令が止まるまで実行し、止まった理由と完了した命令の数 @test(sake-x64::exec contract::running_stops_at_the_gate_and_the_budget)
/// - 変える: bus, cpu
///
/// 篩型で絞らない: 実行量は全ての値を受け付ける。完了の数は実行量を超えないが、繰り返しの不変条件は篩型に書けない
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate<Addr64>>, u64) -> Ran)]
pub fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> Ran {
    let mut steps = 0u64;
    loop {
        let at = Addr64::new(cpu.rip);
        if gate.is_some_and(|gate| gate.contains(at)) {
            return Ran { exit: Exit::Gate(at), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        match step(cpu, bus) {
            Ok(_) => steps = steps.saturating_add(1),
            Err(exit) => return Ran { exit, steps: steps.saturating_add(completed(exit)) },
        }
    }
}

impl Interpreted for Cpu {
    type Exit = Exit;

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut B, u64) -> Ran)]
    fn interpret<B: Bus<Addr64>>(&mut self, bus: &mut B, budget: u64) -> Ran {
        run(self, bus, None, budget)
    }
}
