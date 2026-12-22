//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。
//!
//! # 契約
//!
//! - 一つの命令 (文字列命令では一回の繰り返し) は、完了するか、状態を何も変えないかの
//!   どちらかである。fault を返したとき、CPU の状態とメモリは命令の前のままである。
//! - 一つの命令がメモリへ書くのは一度だけで、他の全ての読み出しと計算の後である。
//!   実行の本体 ([`Ctx`]) は読み出ししかできず、書き込みは値 ([`Store`]) として返す。
//! - 実行量の単位は命令一つ (文字列命令では繰り返し一回)。翻訳の区切りや最適化で変わらない。

use crate::alu::Update;
use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::{Count, MemRef, Place, Seg, Target, Trap, Value};
use crate::segment::{SegmentLoad, Selectors};
use crate::state::{Cpu, Flags, Reg, Regs, Width};

mod execute;
mod ops;
pub(crate) mod x87;
mod sse;
pub mod cpuid;

/// メモリへのアクセスの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
    /// 命令としての読み出し。
    Execute,
}

/// アクセスが失敗した理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// アドレスに内容が無い。
    NotPresent,
    /// 権限が無い。
    Protection,
    /// 見張りのページ (PAGE_GUARD) に触れた。見張りは一度で外れ、同じアクセスをやり直すと元の権限で通る。
    Guard,
}

/// メモリアクセスの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemFault {
    /// 失敗した最初のアドレス。
    pub addr: u32,
    /// アクセスの種類。
    pub access: Access,
    /// 理由。
    pub cause: Cause,
}

impl MemFault {
    /// 命令 `op` の実行で起きた失敗として報せる形。読んで書き戻す命令の読み出しの失敗は、実機と同じく
    /// 書き込みの失敗にする (参照実行器と翻訳した実行の両方がこれを通す)。
    ///
    /// # 契約
    /// - 後: `op` が読んで書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub const fn reported_for(self, op: crate::inst::Op) -> MemFault {
        match self.access {
            Access::Read if op.writes_back_memory() => MemFault { access: Access::Write, ..self },
            Access::Read | Access::Write | Access::Execute => self,
        }
    }
}

/// ゲストのメモリへの明示的なアクセス。
///
/// どの操作も、範囲の全部が成功するか、何も変えずに失敗するかのどちらかでなければならない。
/// 範囲がアドレス空間の終わりをまたぐアクセスは失敗として返す。
pub trait Bus {
    /// `addr` から `out` の長さだけ読む。
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも読めないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `out` が `addr` からの内容
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 実装は失敗の理由を控えてよく、`out` の中身は決めない。ゲストのメモリは変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault>;
    /// `addr` から `out` の長さだけ、命令として読む。
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも命令として読めないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `out` が `addr` からの内容
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 実装は失敗の理由を控えてよく、`out` の中身は決めない。ゲストのメモリは変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault>;
    /// `addr` から `data` を書く。
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも書けないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `addr` からの内容が `data`
    /// - 変える: self
    /// - 失敗: 変えうる self — 実装は失敗の理由を控えてよい。ゲストのメモリは一バイトも変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault>;
}

/// 実行器が扱わない命令に当たったときの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// 命令のアドレス。
    pub eip: u32,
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
    /// EIP が境界の範囲 ([`Gate`]) に入った。値はそのアドレス。
    Gate(u32),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault),
    /// CPU の例外、またはソフトウェア割り込み。
    Trap(Trap),
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のままである。
    Unsupported(Unsupported),
    /// RDTSC (2 バイト) に当たった。時計は実行器の外にあるので、状態は命令の前のままで、実行の統括が EDX:EAX を書いて
    /// EIP を 2 進める。
    TimeStamp,
    /// セグメントレジスタへの MOV に当たった。セレクタは読めているが、記述子の表は実行器の外にあるので、状態は命令の
    /// 前のままで、実行の統括が記述子を調べて [`Cpu::load_segment`] で命令を終える。
    LoadSegment(SegmentLoad),
}

/// 実行器から外 (API の呼び出し、スレッドの終わり) へ出る境界のアドレス範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    /// 最初のアドレス。
    pub first: u32,
    /// 最後のアドレス。
    pub last: u32,
}

impl Gate {
    /// `addr` が範囲の中か。
    ///
    /// # 契約
    /// - 後: `first <= addr <= last` なら `true` @test(a_gate_stops_before_running_anything_there)
    #[must_use]
    ///
    /// 篩型で絞らない: 番地は全ての値を受け付け、戻り値は真偽
    #[flux_rs::spec(fn(Self, u32) -> bool)]
    pub const fn contains(self, addr: u32) -> bool {
        self.first <= addr && addr <= self.last
    }
}

/// 一つのブロックに入れる命令の数の上限 (1 以上 [`BlockLimit::MAX`] 以下)。参照実行器でまとめて走らせる区切り、
/// baseline の翻訳、最適化の段の持ち上げは、どれも同じ値を受け取る (段ごとに別の上限を持てない)。
/// 範囲は篩型の不変条件が守る (0 や上限を越える値を作れない)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(1 <= n && n <= 64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockLimit(#[flux_rs::field(usize[n])] usize);

impl BlockLimit {
    /// 一命令だけのブロック。
    pub const ONE: BlockLimit = BlockLimit(1);
    /// 上限の最大 (既定の翻訳の形はこれを使う)。
    pub const MAX: BlockLimit = BlockLimit(64);

    /// 命令 `count` 個までのブロック。0 か [`BlockLimit::MAX`] を越えるなら `None`。
    ///
    /// # 契約
    /// - 拒む: 0 か 64 を越えるなら `None` @flux
    /// - 後: 命令 `count` 個までの上限 @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(count: usize) -> Option<BlockLimit[count]>)]
    #[must_use]
    pub const fn new(count: usize) -> Option<BlockLimit> {
        if 1 <= count && count <= 64 { Some(BlockLimit(count)) } else { None }
    }

    /// 命令の数の上限。
    ///
    /// # 契約
    /// - 後: 上限の命令の数 (1 以上 64 以下) @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(BlockLimit[@n]) -> usize[n])]
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }

    /// 命令を `count` 個入れたブロックが上限に届いたか。
    ///
    /// # 契約
    /// - 後: `count` が上限以上なら `true` @flux @test(a_block_limit_is_reached_at_its_count) @test(every_block_limit_holds_in_every_tier)
    #[flux_rs::sig(fn(BlockLimit[@n], count: usize) -> bool[count >= n])]
    #[must_use]
    pub const fn reached(self, count: usize) -> bool {
        count >= self.0
    }
}

/// [`run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 止まった理由。
    pub exit: Exit,
    /// 完了した命令の数。
    pub steps: u64,
}

/// 完了した一つの命令についての情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// この命令が書いたフラグのうち、仕様が値を定めていないビット。
    pub undefined: u32,
}

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
struct Store {
    addr: u32,
    bytes: [u8; 32],
    len: u8,
    /// 書くバイトの印 (ビット i が 1 なら `bytes[i]` を書く)。MASKMOVDQU の他は全て 1。
    mask: u32,
}

impl Store {
    /// 書く (印の立つバイトの続きごとに一度)。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `Fault` (それより前の続きは書いた後)
    /// - 後: `addr` から、印の立つ `bytes` を書いた
    /// - 変える: bus
    /// - 失敗: 変えうる bus — 印の立つバイトの続きの、失敗したものより前は書いた
    fn write<B: Bus>(&self, bus: &mut B) -> Result<(), Exit> {
        let data = self.bytes.get(..usize::from(self.len)).unwrap_or(&self.bytes);
        if self.mask == u32::MAX {
            return bus.store(self.addr, data).map_err(Exit::Fault);
        }
        let mut at = 0usize;
        while at < data.len() {
            let selected = |i: usize| u32::try_from(i).is_ok_and(|i| self.mask.checked_shr(i).is_some_and(|bits| bits & 1 != 0));
            if !selected(at) {
                at += 1;
                continue;
            }
            let start = at;
            while at < data.len() && selected(at) {
                at += 1;
            }
            let addr = self.addr.wrapping_add(u32::try_from(start).unwrap_or(0));
            bus.store(addr, data.get(start..at).unwrap_or(&[])).map_err(Exit::Fault)?;
        }
        Ok(())
    }

    /// # 契約
    /// - 後: `addr` へ幅 `width` の `value` (小さい順) を書く書き込み
    ///
    /// 篩型で絞らない: 番地と値は全てのビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(u32, Width, u32) -> Store)]
    const fn value(addr: u32, width: Width, value: u32) -> Self {
        let mut bytes = [0; 32];
        let [b0, b1, b2, b3] = value.to_le_bytes();
        bytes[0] = b0;
        bytes[1] = b1;
        bytes[2] = b2;
        bytes[3] = b3;
        let len = match width {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        Store { addr, bytes, len, mask: u32::MAX }
    }

    /// `data` (32 バイトまで。超えた分は書かない) を `addr` から書く。
    ///
    /// # 契約
    /// - 後: `addr` へ `data` の先頭 32 バイトまでを書く書き込み
    ///
    /// 篩型で絞らない: 切れ端はどの長さも受け付け (32 を超える分は書かない)、番地は全ての値
    #[flux_rs::spec(fn(u32, &[u8]) -> Store)]
    fn bytes(addr: u32, data: &[u8]) -> Store {
        let mut bytes = [0; 32];
        let len = data.len().min(bytes.len());
        if let (Some(to), Some(from)) = (bytes.get_mut(..len), data.get(..len)) {
            to.copy_from_slice(from);
        }
        Store { addr, bytes, len: u8::try_from(len).unwrap_or(0), mask: u32::MAX }
    }
}

/// FNSAVE・FXSAVE の像の書き込み。像は [`Store`] に入らないので、書くときに命令の前の状態から作る。
#[derive(Clone, Copy, Debug)]
enum Saved {
    /// FNSAVE の形 `layout` の x87 の像。
    X87 {
        /// 番地。
        addr: u32,
        /// 形。
        layout: crate::inst::x87::Layout,
    },
    /// FXSAVE の像 (x87 と SSE)。
    Fx {
        /// 番地 (16 の倍数)。
        addr: u32,
    },
}

/// MMX の命令の書き込みが失敗したときにも残る、x87 から MMX の状態への移り (Intel の実機で測った振る舞い:
/// checks/x86-oracle の mmx_faults_keep_the_measured_transition)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreFault {
    /// TOP だけが 0 になる (MOVD m32, mm・MOVQ m64, mm・MOVNTQ)。
    Top,
    /// TOP が 0 になり、全てのレジスタが空きでなくなる (MASKMOVQ)。
    Enter,
}

/// 命令の後に起こすトラップと、書き込み。
struct Done {
    store: Option<Store>,
    saved: Option<Saved>,
    after: Option<Trap>,
    /// 書き込みが失敗したときにも残る x87 の状態の変化 (MMX の書き込みの命令だけ)。
    fault: Option<StoreFault>,
}

impl Done {
    const NOTHING: Done = Done { store: None, saved: None, after: None, fault: None };

    /// # 契約
    /// - 後: 書き込み `store` だけをして、後のトラップの無い完了
    const fn store(store: Option<Store>) -> Done {
        Done { store, saved: None, after: None, fault: None }
    }

    /// # 契約
    /// - 後: FNSAVE・FXSAVE の像の書き込み `saved` だけをして、後のトラップの無い完了
    const fn saved(saved: Saved) -> Done {
        Done { store: None, saved: Some(saved), after: None, fault: None }
    }
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`next` は命令の後の状態になる写し。
struct Ctx<'a, B> {
    old: &'a Cpu,
    next: Regs,
    /// x87 の命令が書く x87 の状態 (x87 の命令のときだけ写す)。写しは `step` の中にあり、文脈は指すだけにする
    /// (値で持つと、どの命令でも文脈を作って分ける度に写しの大きさの分を動かす)。
    fpu: &'a mut Option<crate::fpu::Fpu>,
    /// SSE の命令が書く SSE の状態 (SSE の命令のときだけ写す)。`fpu` と同じく指すだけにする。
    sse: &'a mut Option<crate::sse::Sse>,
    bus: &'a mut B,
    undefined: u32,
}

/// セグメントの基底を足す前の実効アドレス。
///
/// # 契約
/// - 後: 基底 + 添字 × 2^scale + 変位 (32 ビットの番地なら 2^32、16 ビットなら 2^16 で回る)
///
/// 篩型で絞らない: 番地は 2 の冪で回る算術の全てのビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&Regs, MemRef) -> u32)]
pub(crate) fn offset_of(cpu: &Regs, mem: MemRef) -> u32 {
    let base = mem.base.map_or(0, |reg| cpu.reg(reg));
    let index = mem.index.map_or(0, |(reg, scale)| cpu.reg(reg) << (scale & 3));
    base.wrapping_add(index).wrapping_add(mem.disp) & mem.addr.mask()
}

/// # 契約
/// - 後: セグメント `seg` の基底 (平らなら 0、FS・GS はその基底)
///
/// 篩型で絞らない: 基底は全てのビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&Regs, Seg) -> u32)]
const fn segment_base(cpu: &Regs, seg: Seg) -> u32 {
    match seg {
        Seg::Flat => 0,
        Seg::Fs => cpu.fs_base,
        Seg::Gs => cpu.gs_base,
    }
}

/// # 契約
/// - 後: セグメントの基底 + 実効アドレス (2^32 で回る)
///
/// 篩型で絞らない: 番地は全てのビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&Regs, MemRef) -> u32)]
fn address_of(cpu: &Regs, mem: MemRef) -> u32 {
    segment_base(cpu, mem.seg).wrapping_add(offset_of(cpu, mem))
}

/// 番地 `addr` からの幅 `width` の値を読む。
///
/// # 契約
/// - 拒む: 読めなければ、その失敗
/// - 後: `addr` からの幅 `width` の値 (小さい順)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 読んだ値は幅に収まるが、バイト列からの再構成はビット演算なので値は篩型に載らない。番地は全ての値
#[inline]
#[flux_rs::spec(fn(&mut B, Width, u32) -> Result<u32, MemFault>)]
pub(crate) fn load_value<B: Bus>(bus: &mut B, width: Width, addr: u32) -> Result<u32, MemFault> {
    let mut bytes = [0; 4];
    let out = match width {
        Width::W8 => &mut bytes[..1],
        Width::W16 => &mut bytes[..2],
        Width::W32 => &mut bytes[..],
    };
    bus.load(addr, out)?;
    Ok(u32::from_le_bytes(bytes))
}

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 拒む: 読めなければ `Fault`
    /// - 後: `addr` からの幅 `width` の値 (小さい順)
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 読んだ値は幅に収まるが、バイト列からの再構成はビット演算なので値は篩型に載らない。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<u32, Exit>)]
    fn load(&mut self, width: Width, addr: u32) -> Result<u32, Exit> {
        load_value(self.bus, width, addr).map_err(Exit::Fault)
    }

    /// `addr` から `N` バイトを読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Fault`
    /// - 後: `addr` からの `N` バイト
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: バイト数は型の引数 N が決め、番地は全ての値
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<[u8; N], Exit>)]
    fn load_array<const N: usize>(&mut self, addr: u32) -> Result<[u8; N], Exit> {
        let mut bytes = [0; N];
        self.bus.load(addr, &mut bytes).map_err(Exit::Fault)?;
        Ok(bytes)
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: 命令の前の状態での、場所 `place` の幅 `width` の値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u32, Exit>)]
    fn read(&mut self, width: Width, place: Place) -> Result<u32, Exit> {
        match place {
            Place::Reg(reg) => Ok(self.old.part(reg)),
            Place::Mem(mem) => self.load(width, address_of(self.old, mem)),
        }
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: 即値ならその値、場所ならその幅 `width` の値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Width, Value) -> Result<u32, Exit>)]
    fn value(&mut self, width: Width, value: Value) -> Result<u32, Exit> {
        match value {
            Value::Place(place) => self.read(width, place),
            Value::Imm(imm) => Ok(imm),
        }
    }

    /// 場所へ書く。レジスタなら `next` を変え、メモリなら書き込みを返す。
    ///
    /// # 契約
    /// - 拒む: レジスタへ書いたときは `None` (書き込みは無い)
    /// - 後: メモリなら、命令の前の状態で求めた番地へ幅 `width` の `value` を書く書き込み
    /// - 変える: self.next
    ///
    /// 篩型で絞らない: 値はビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Width, Place, u32) -> Option<Store>)]
    fn write(&mut self, width: Width, place: Place, value: u32) -> Option<Store> {
        match place {
            Place::Reg(reg) => {
                self.next.set_part(reg, value);
                None
            }
            Place::Mem(mem) => Some(Store::value(address_of(self.old, mem), width, value)),
        }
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
    fn carry(&self) -> bool {
        self.old.flags.any(Flags::CF)
    }

    /// スタックへ積む書き込みを作り、ESP を進める。
    ///
    /// # 契約
    /// - 後: ESP を 4 減らし、新しい ESP へ `value` を書く書き込み
    /// - 変える: self.next
    ///
    /// 篩型で絞らない: スタックの番地は 2^32 で回る算術の全てのビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, u32) -> Store)]
    const fn push(&mut self, value: u32) -> Store {
        let esp = self.next.reg(Reg::Esp).wrapping_sub(4);
        self.next.set_reg(Reg::Esp, esp);
        Store::value(esp, Width::W32, value)
    }

    /// スタックから下ろし、ESP を進める。
    ///
    /// # 契約
    /// - 拒む: スタックの先頭を読めなければ `Fault`
    /// - 後: スタックの先頭の値を返し、ESP を 4 増やした
    /// - 変える: self.bus, self.next
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Exit>)]
    fn pop(&mut self) -> Result<u32, Exit> {
        let esp = self.next.reg(Reg::Esp);
        let value = self.load(Width::W32, esp)?;
        self.next.set_reg(Reg::Esp, esp.wrapping_add(4));
        Ok(value)
    }

    /// スタックへ `value` の下の 16 ビットを積む書き込みを作り、ESP を進める (PUSHFW)。
    ///
    /// # 契約
    /// - 後: ESP を 2 減らし、新しい ESP へ `value` の下の 16 ビットを書く書き込み @test(word_flags_push_and_pop_two_bytes)
    /// - 変える: self.next
    ///
    /// 篩型で絞らない: スタックの番地は 2^32 で回る算術の全てのビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, u32) -> Store)]
    const fn push_word(&mut self, value: u32) -> Store {
        let esp = self.next.reg(Reg::Esp).wrapping_sub(2);
        self.next.set_reg(Reg::Esp, esp);
        Store::value(esp, Width::W16, value & 0xFFFF)
    }

    /// スタックから 16 ビットを下ろし、ESP を進める (POPFW)。
    ///
    /// # 契約
    /// - 拒む: スタックの先頭を読めなければ `Fault`
    /// - 後: スタックの先頭の 16 ビット (上は 0) を返し、ESP を 2 増やした @test(word_flags_push_and_pop_two_bytes)
    /// - 変える: self.bus, self.next
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Exit>)]
    fn pop_word(&mut self) -> Result<u32, Exit> {
        let esp = self.next.reg(Reg::Esp);
        let value = self.load(Width::W16, esp)?;
        self.next.set_reg(Reg::Esp, esp.wrapping_add(2));
        Ok(value)
    }

    /// # 契約
    /// - 後: 即値の回数か、命令の前の CL (8 ビット) @flux
    #[flux_rs::spec(fn(&Self, Count) -> u32{v: v < 256})]
    fn count(&self, count: Count) -> u32 {
        match count {
            Count::Imm(imm) => crate::u8_to_u32(imm),
            Count::Cl => {
                // CL は ECX の最下位のバイト。
                let [cl, ..] = self.old.reg(Reg::Ecx).to_le_bytes();
                crate::u8_to_u32(cl)
            }
        }
    }

    /// # 契約
    /// - 拒む: 間接の分岐先を読めなければ `Fault`
    /// - 後: 分岐先のアドレス
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    ///
    /// 篩型で絞らない: 分岐先は全てのビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Target) -> Result<u32, Exit>)]
    fn target(&mut self, target: Target) -> Result<u32, Exit> {
        match target {
            Target::Direct(addr) => Ok(addr),
            Target::Indirect(place) => self.read(Width::W32, place),
        }
    }
}


/// EIP の命令を、読める範囲で読む。読めた数と、途中で失敗したならその失敗を返す。
///
/// # 契約
/// - 後: `eip` から読めた最大 15 バイト、その数、途中で読めなくなったならその失敗
/// - 変える: bus
///
/// 篩型で絞らない: 読めた数は 15 以下だが、繰り返しで数えるので篩型の検査器は追えない
#[flux_rs::spec(fn(&mut B, u32) -> ([u8; 15], u8, Option<MemFault>))]
pub(crate) fn fetch<B: Bus>(bus: &mut B, eip: u32) -> ([u8; 15], u8, Option<MemFault>) {
    let mut bytes = [0; 15];
    if bus.fetch(eip, &mut bytes).is_ok() {
        return (bytes, MAX_LEN, None);
    }
    // 命令が読める範囲の終わり近くにある。一バイトずつ、読めるところまで読む。
    let mut len = 0;
    let mut addr = eip;
    for byte in &mut bytes {
        if let Err(fault) = bus.fetch(addr, core::slice::from_mut(byte)) {
            return (bytes, len, Some(fault));
        }
        len = len.wrapping_add(1);
        addr = addr.wrapping_add(1);
    }
    (bytes, len, None)
}

/// `eip` の命令を読んで解読する。読めない・解読できないなら、その命令を実行したときの止まる
/// 理由 (状態は変えない) を返す。コンパイラも、翻訳する命令をここで読む。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`、15 バイトを超えれば `Trap(TooLong)`、扱わない命令は `Unsupported`、定義されていない命令は `Trap(InvalidOpcode)`
/// - 後: `eip` の命令の解読 @test(unsupported_and_undefined_instructions_are_different) @test(an_instruction_longer_than_fifteen_bytes_is_refused) @test(fetching_past_the_end_of_memory_faults_as_execute)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない) @test(fetching_past_the_end_of_memory_faults_as_execute)
///
/// 篩型で絞らない: 番地は全ての値を受け付け、戻り値は命令
#[flux_rs::spec(fn(&mut B, u32) -> Result<crate::inst::Inst, Exit>)]
pub fn fetch_decode<B: Bus>(bus: &mut B, eip: u32) -> Result<crate::inst::Inst, Exit> {
    let (bytes, len, fault) = fetch(bus, eip);
    match decode(bytes.get(..usize::from(len)).unwrap_or(&bytes), eip) {
        Ok(inst) => Ok(inst),
        // 15 バイト読めていれば `Short` にはならない。読めなかった理由が必ずある。
        Err(DecodeError::Short) => Err(fault.map_or(Exit::Trap(Trap::TooLong), Exit::Fault)),
        Err(DecodeError::Unsupported) => Err(Exit::Unsupported(Unsupported { eip, bytes, len })),
        Err(DecodeError::Invalid) => Err(Exit::Trap(Trap::InvalidOpcode)),
        Err(DecodeError::TooLong) => Err(Exit::Trap(Trap::TooLong)),
    }
}

/// 命令を一つ実行する。
///
/// 失敗のうち [`Exit::Fault`]・[`Exit::Unsupported`] と、命令の先頭を指す例外
/// (`DivideError`・`InvalidOpcode`・`Privileged`・`TooLong`・`FloatError`) では、状態は変わらない。
/// それ以外のトラップでは、命令は完了している。
///
/// # 契約
/// - 拒む: 止まる理由 (fault、扱わない命令、CPU の例外、ソフトウェア割り込み、一命令ごとのトラップ)
/// - 後: 命令を一つ (文字列命令では一回の繰り返し) 実行し、書き込みは他の全ての読み出しの後に一度だけ行い、未定義にしたフラグのビットを返す @test(the_reference_interpreter_matches_the_real_cpu) @test(a_faulting_store_changes_nothing) @test(push_and_pop_move_the_stack_by_four)
/// - 変える: bus, cpu.regs, cpu.fpu, cpu.sse
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — 命令の後のトラップ (INT3・INTO・INT n・一命令ごとのトラップ) では命令は完了して状態とメモリを書く。#XM では MXCSR の例外のフラグ (MMX の変換では x87 から MMX の状態への移りも) だけを書く。fault・扱わない命令・命令の先頭を指す例外では状態もメモリも変えない (MMX の命令の書き込みの fault では、実機と同じく x87 の TOP を 0 にし、MASKMOVQ は全てのレジスタを空きでなくもする。Bus の実装は失敗の理由を控えてよい) @test(a_faulting_store_changes_nothing) @test(a_faulting_call_does_not_push_the_return_address) @test(division_errors_say_why_and_leave_the_state)
pub fn step<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Result<Stepped, Exit> {
    let decoded = decode_at(bus, cpu.eip);
    step_decoded(cpu, bus, decoded)
}

/// 番地 `eip` で読んで解読した命令 (読めない・解読できないなら、その命令を実行したときの止まる理由)。
/// 作れるのは [`decode_at`] だけで、[`step_decoded`] は解読し直さずに実行する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoded {
    eip: u32,
    inst: Result<crate::inst::Inst, Exit>,
}

impl Decoded {
    /// 解読した命令 (読めない・解読できないなら止まる理由)。
    ///
    /// # 契約
    /// - 拒む: [`fetch_decode`] が拒む理由
    /// - 後: 解読した命令 @test(a_decoded_step_matches_the_plain_step)
    pub const fn inst(&self) -> Result<crate::inst::Inst, Exit> {
        self.inst
    }
}

/// `eip` の命令を読んで解読し、[`step_decoded`] へ渡せる形にする (区切りを調べてから同じ命令を実行する
/// 参照実行器が、命令を二度読んで解読しないため)。
///
/// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
///
/// # 契約
/// - 後: `eip` と [`fetch_decode`] の結果 @test(a_decoded_step_matches_the_plain_step)
/// - 変える: bus
#[flux_rs::sig(fn(&mut B, eip: u32) -> Decoded)]
pub fn decode_at<B: Bus>(bus: &mut B, eip: u32) -> Decoded {
    Decoded { eip, inst: fetch_decode(bus, eip) }
}

/// [`decode_at`] で解読した命令を一つ実行する ([`step`] と同じ意味)。`decoded` が今の EIP で解読したもので
/// なければ、今の EIP で読み直す。
///
/// # 契約
/// - 拒む: [`step`] と同じ
/// - 後: [`step`] と同じ。命令は今の EIP で解読したもの (`decoded` がそうなら読み直さない) @test(a_decoded_step_matches_the_plain_step)
/// - 変える: bus, cpu.regs, cpu.fpu, cpu.sse
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — [`step`] と同じ @test(a_decoded_step_matches_the_plain_step) @test(a_faulting_store_changes_nothing)
pub fn step_decoded<B: Bus>(cpu: &mut Cpu, bus: &mut B, decoded: Decoded) -> Result<Stepped, Exit> {
    let eip = cpu.eip;
    let inst = if decoded.eip == eip { decoded.inst? } else { fetch_decode(bus, eip)? };
    step_inst(cpu, bus, inst)
}

/// 触れた番地の最上位のビットだけを、触れた順に覚える空のメモリ (読むと 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Probe {
    halves: u64,
}

impl Probe {
    /// # 契約
    /// - 後: これまでの番地の列の後に `addr` を足した
    /// - 変える: self.halves
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn touch(&mut self, addr: u32) {
        self.halves = self.halves.rotate_left(1) ^ u64::from(addr >> 31);
    }
}

impl Bus for Probe {
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(addr);
        out.fill(0);
        Ok(())
    }

    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, _data: &[u8]) -> Result<(), MemFault> {
        self.touch(addr);
        Ok(())
    }
}

/// 状態 `cpu` での命令 `inst` が、接頭辞の選ぶセグメントを通してメモリに触れるか。基底を 0 と 2^31 にした二つの写しで
/// 実行し、触れる番地が変わるかを見る。空のセグメントを選んだ命令だけがここへ来るので、他の命令は番地を求める度に
/// 空かどうかを調べない。
///
/// # 契約
/// - 後: 命令がそのセグメントの番地に触れる (触れる前に止まるなら `false`) @test(an_access_through_an_empty_segment_is_a_protection_fault)
#[cold]
fn touches_segment(cpu: &Cpu, inst: crate::inst::Inst) -> bool {
    let halves = |base| {
        let mut copy = *cpu;
        copy.selectors = Selectors::WINDOWS;
        copy.regs.fs_base = base;
        copy.regs.gs_base = base;
        let mut probe = Probe::default();
        // 止まり方は基底に依らない (空のメモリは失敗しない)。
        let stopped = step_inst(&mut copy, &mut probe, inst).err();
        (probe, stopped)
    };
    halves(0) != halves(1 << 31)
}

/// 解読した命令 `inst` を今の EIP の命令として一つ実行する ([`step`] と同じ意味。命令のバイトは読まない)。Guest SSA の
/// ブロックの実行 (sake-ssa の eval) が、x87 の命令を参照実行器そのもので行うのに使う。
///
/// # 契約
/// - 拒む: [`step`] と同じ (読めない・解読できない命令を除く)
/// - 後: [`step`] と同じ。命令は `inst` (次の EIP は今の EIP に `inst.len` を足した値) @test(a_decoded_step_matches_the_plain_step)
/// - 変える: bus, cpu.regs, cpu.fpu, cpu.sse
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — [`step`] と同じ @test(a_decoded_step_matches_the_plain_step)
#[inline]
pub fn step_inst<B: Bus>(cpu: &mut Cpu, bus: &mut B, inst: crate::inst::Inst) -> Result<Stepped, Exit> {
    if inst.seg != Seg::Flat && cpu.selectors.empty().hit(inst.seg) && touches_segment(cpu, inst) {
        return Err(Exit::Trap(Trap::Protection));
    }
    let eip = cpu.eip;
    let single_step = cpu.flags.any(Flags::TF);
    let mut next = cpu.regs;
    next.eip = eip.wrapping_add(u32::from(inst.len));
    let (mut fpu, mut sse) = (None, None);
    let mut ctx = Ctx { old: cpu, next, fpu: &mut fpu, sse: &mut sse, bus, undefined: 0 };
    let done = ctx.execute(inst.op);
    let (next, undefined) = (ctx.next, ctx.undefined);
    let done = match done {
        Ok(done) => done,
        // #XM は命令の前の状態のまま止まるが、MXCSR の例外のフラグは立つ。MM レジスタを書く変換 (CVTPS2PI など) は、
        // x87 から MMX の状態への移り (TOP と空きの印) を済ませた後で止まる。#XM を起こす命令で x87 の写しを書くのは
        // その移りだけ (SSE の命令は x87 の写しを作らない)。
        Err(Exit::Trap(Trap::SimdError(unmasked))) => {
            if let Some(sse) = sse {
                cpu.sse.set_mxcsr_bits(sse.mxcsr_bits());
            }
            if let Some(fpu) = fpu {
                cpu.fpu = fpu;
            }
            return Err(Exit::Trap(Trap::SimdError(unmasked)));
        }
        Err(Exit::Fault(fault)) => return Err(Exit::Fault(fault.reported_for(inst.op))),
        Err(exit @ (Exit::Budget | Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_))) => return Err(exit),
    };
    if let Some(store) = done.store
        && let Err(exit) = store.write(bus)
    {
        match done.fault {
            Some(StoreFault::Top) => cpu.fpu.clear_top(),
            Some(StoreFault::Enter) => {
                let _ = cpu.fpu.enter_mmx();
            }
            None => {}
        }
        return Err(exit);
    }
    match done.saved {
        Some(Saved::X87 { addr, layout }) => {
            let (image, len) = x87::image(&cpu.fpu, layout);
            bus.store(addr, image.get(..len).unwrap_or(&image)).map_err(Exit::Fault)?;
        }
        Some(Saved::Fx { addr }) => {
            let image = crate::context::fx_saved(&cpu.fpu, &cpu.sse);
            bus.store(addr, image.get(..crate::context::FX_WRITTEN).unwrap_or(&image)).map_err(Exit::Fault)?;
        }
        None => {}
    }
    cpu.regs = next;
    if let Some(fpu) = fpu {
        cpu.fpu = fpu;
    }
    if let Some(sse) = sse {
        cpu.sse = sse;
    }
    if let Some(trap) = done.after {
        return Err(Exit::Trap(trap));
    }
    if single_step {
        return Err(Exit::Trap(Trap::SingleStep));
    }
    Ok(Stepped { undefined })
}

/// [`step`] が `exit` で止まったとき、その命令を完了した数に数えるか (命令の後のトラップは 1、
/// 命令の前の状態のまま止まったものは 0)。
///
/// # 契約
/// - 後: 命令の後のトラップなら 1、命令の前の状態のまま止まったものは 0 @test(the_budget_counts_instructions_and_rep_iterations)
#[must_use]
#[flux_rs::spec(fn(Exit) -> u64{v: v <= 1})]
pub const fn completed(exit: Exit) -> u64 {
    match exit {
        Exit::Trap(Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep) => 1,
        Exit::Trap(Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::FloatError(_) | Trap::SimdError(_) | Trap::Protection)
        | Exit::Budget
        | Exit::Gate(_)
        | Exit::Fault(_)
        | Exit::Unsupported(_)
        | Exit::TimeStamp
        | Exit::LoadSegment(_) => 0,
    }
}

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
///
/// `gate` があれば、EIP がその範囲に入った時点で、その命令を読まずに止まる。
///
/// # 契約
/// - 後: 境界 `gate` に入るか (その命令を読まずに)、`budget` 個の命令を完了するか、命令が止まるまで実行し、止まった理由と完了した命令の数 @test(a_gate_stops_before_running_anything_there) @test(the_budget_counts_instructions_and_rep_iterations) @test(the_reference_interpreter_matches_the_real_cpu)
/// - 変える: bus, cpu.regs, cpu.fpu, cpu.sse
///
/// 篩型で絞らない: 実行量は全ての値を受け付ける。完了の数は実行量を超えないが、繰り返しの不変条件は篩型に書けない
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate>, u64) -> Ran)]
pub fn run<B: Bus>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Ran {
    let mut steps = 0u64;
    loop {
        if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            return Ran { exit: Exit::Gate(cpu.eip), steps };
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
