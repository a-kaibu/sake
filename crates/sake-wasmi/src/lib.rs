//! sake-wasmi: 翻訳したブロック ([`sake_wasm`]) を Wasm の解釈器 wasmi で動かす実行器
//! ([`sake_wasm::dispatch::Engine`] の実装)。
//!
//! メモリの import (`load`・`store`) は、呼び出しを中断して返り ([`wasmi`] の再開できる
//! 呼び出し)、ここでゲストのメモリ (`Bus`) で答えてから再開する。ゲストのメモリを wasmi の
//! 記憶に預けないので、どんな寿命の `Bus` でも動かせる。演算の import は
//! [`sake_wasm::helpers::call`] がその場で答える (型の決まった関数で、呼び出しごとに確保しない)。読み込む module は
//! wasmi が検証する。
//! 速い経路の表は、呼び出しの初めと、表に載せた後ごとに `env.guest` の先頭へ写す (表を変えるのは
//! ホストだけなので、写しはいつも同じ内容)。ゲストのメモリの領域は `env.guest` の [`REGION_AT`] から。
//! つなぎの表は Store の中の funcref の表で、それを import するのはつなぎの module
//! ([`sake_wasm::chain`]) だけである。ブロックはその `env.chain` を末尾呼び出しし、`chain` が
//! 末尾呼び出し (`return_call_indirect`、wasmi では既定で使える) で表の中のブロックへ移る。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

mod machine;
pub mod wide;

pub use self::machine::{Block, Failure, WasmiRegion};

use core::fmt;

use sake_cpu::Cpu;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_guestmem::tlb::{TLB_ENTRY_BYTES, TLB_NEVER, TLB_SLOTS};
use sake_wasm::abi::{self, Import, RUNNING, Running};
use sake_wasm::batch::Batch;
use sake_wasm::dispatch::{Called, Chain, Engine, Loader};
use sake_wasm::float;
use sake_wasm::helpers;
use wasmi::{Caller, Error, Linker};

use self::machine::{Machine, Outcome, Placed, Scratch, Setup, suspend};

/// helpers が受け付けなかった演算の呼び出し (wasmi の誤りに包んで止める)。
#[derive(Debug)]
struct Refused(helpers::BadCall);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl core::error::Error for Refused {}

impl wasmi::errors::HostError for Refused {}

/// 一つの欄も当たらない、速い経路の表の一項目 (どの語も [`TLB_NEVER`])。
const NEVER: [u8; 12] = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const _: () = assert!(TLB_ENTRY_BYTES == 12 && TLB_NEVER == 1, "NEVER は表の一項目");
/// `env.guest` の中の領域の始まり。
const REGION_AT: u32 = 1 << 16;
const _: () = assert!(TLB_SLOTS * TLB_ENTRY_BYTES <= REGION_AT, "表の写しは領域の前に収める");

impl Placed for u32 {
    const SCRATCH: Scratch = Scratch { at: abi::SCRATCH, bytes: abi::SCRATCH_BYTES };

    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Machine) -> Result<u32, Failure>)]
    fn running(machine: &Machine) -> Result<u32, Failure> {
        machine.word(RUNNING)
    }
}

/// wasmi の上の、32 ビットのブロックの実行器。
pub struct Wasmi {
    machine: Machine,
}

/// 演算の import `import` を引数 `args` で答える (呼び出しごとに確保しない固定の長さの配列で)。
///
/// # 契約
/// - 拒む: helpers が受け付けなければ (メモリの import、引数か結果の数が型と違う、知らない番号) wasmi の誤り
/// - 後: helpers::call と同じ答え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (数が違えば helpers が拒む)
#[flux_rs::spec(fn(Import, [i32; P]) -> Result<[i32; R], Error>)]
fn answer<const P: usize, const R: usize>(import: Import, args: [i32; P]) -> Result<[i32; R], Error> {
    let mut out = [0i32; R];
    helpers::call(import, &args, &mut out).map_err(|bad| Error::host(Refused(bad)))?;
    Ok(out)
}

/// `import` を、型の決まった (引数と結果を wasmi の値の列に詰め替えず、呼び出しごとに確保しない) 関数として
/// `linker` に定義する。引数と結果の数は [`Import::arity`] と同じ (違えばブロックの読み込みが型の違いで失敗する)。
///
/// # 契約
/// - 拒む: wasmi が定義できなければ (同じ名前が二度) その誤り
/// - 後: `env` の `import` の名前に、メモリの import なら中断し、演算の import なら helpers で答える関数を定義した
/// - 変える: linker
/// - 失敗: 変えうる linker — wasmi が同じ名前を拒めば、その関数は足さない (他の import は前のまま)
fn define(linker: &mut Linker<()>, import: Import) -> Result<(), wasmi::errors::LinkerError> {
    let name = import.name();
    match import {
        Import::Load => linker.func_wrap("env", name, |_: Caller<'_, ()>, addr: i32, len: i32| suspend(true, addr.cast_unsigned(), len)),
        Import::Store => linker.func_wrap("env", name, |_: Caller<'_, ()>, addr: i32, len: i32| suspend(false, addr.cast_unsigned(), len)),
        Import::Cond | Import::Popped => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32| answer(import, [a, b]).map(|[r]| r)),
        Import::Pushed => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32| answer(import, [a]).map(|[r]| r)),
        Import::Add | Import::Sub => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32| answer(import, [a, b, c, d]).map(|[x, y, z]| (x, y, z))),
        Import::Logic | Import::Inc | Import::Dec | Import::Neg => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32| answer(import, [a, b]).map(|[x, y, z]| (x, y, z))),
        Import::Shift | Import::DoubleShift => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32, e: i32| answer(import, [a, b, c, d, e]).map(|[x, y, z]| (x, y, z))),
        Import::MulDiv => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32, e: i32| answer(import, [a, b, c, d, e]).map(|[v, w, x, y, z]| (v, w, x, y, z))),
        Import::ImulTruncating => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32| answer(import, [a, b, c]).map(|[x, y, z]| (x, y, z))),
        Import::BitScan => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32| answer(import, [a, b, c]).map(|[w, x, y, z]| (w, x, y, z))),
        Import::BitTest => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32| answer(import, [a]).map(|[x, y]| (x, y))),
    }?;
    Ok(())
}

/// 演算とメモリの import を全て定義する。
///
/// # 契約
/// - 拒む: wasmi が import を定義できなければ失敗
/// - 後: linker に [`Import::ALL`] を定義した
/// - 変える: linker
/// - 失敗: 変えうる linker — 作りかけの linker は呼び出し側が捨てる
fn define_all(linker: &mut Linker<()>) -> Result<(), Failure> {
    for import in Import::ALL {
        define(linker, import)?;
    }
    linker.func_wrap("env", float::EXPORT, |op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32| {
        let float::Answer { value, meta } = float::answer([op, control], [(a, a_exponent), (b, b_exponent)]);
        (value.cast_signed(), meta.cast_signed())
    })?;
    Ok(())
}

impl Wasmi {
    /// 空の実行器。
    ///
    /// # Errors
    ///
    /// wasmi が記憶や import を作れない。
    ///
    /// # 契約
    /// - 拒む: wasmi が記憶や import を作れなければ失敗
    /// - 後: 何も読み込んでいない、つないでいない実行器 @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 失敗: 何も変えない @test(baseline_blocks_with_the_fast_path_run_the_same)
    pub fn new() -> Result<Wasmi, Failure> {
        Ok(Wasmi { machine: Machine::new(Setup { never: &NEVER, region_at: REGION_AT, chain: || Some(sake_wasm::chain::module()), exports: &[sake_wasm::chain::EXPORT, sake_wasm::chain::FLAGS_EXPORT], define: define_all })? })
    }

    /// 状態の記憶の SIMD の部分へ `cpu` の MXCSR と XMM を書く (SSE を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State
    /// - 後: 状態の記憶の MXCSR から abi::encode_simd(cpu) を書く @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.machine
    /// - 失敗: 変えうる self.machine — 借りるだけで、範囲が無ければ書く前に失敗する (state_write と同じ)
    #[inline(never)]
    fn write_simd(&self, cpu: &Cpu) -> Result<(), Failure> {
        self.machine.state_write(abi::MXCSR, &abi::encode_simd(cpu))
    }

    /// 状態の記憶の SIMD の部分から `cpu` の XMM を戻す (SSE を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State (`cpu` は変えない)
    /// - 後: abi::decode_simd で状態の記憶の XMM を `cpu` へ戻す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: cpu
    /// - 失敗: 変えうる cpu — 読めなければ cpu へ書く前に失敗する (decode_simd は長さを先に確かめる)
    #[inline(never)]
    fn read_simd(&self, cpu: &mut Cpu) -> Result<(), Failure> {
        let mut simd = [0; abi::SIMD_LEN];
        self.machine.state_read(abi::MXCSR, &mut simd)?;
        abi::decode_simd(&simd, cpu).ok_or(Failure::State)
    }

    /// `cpu` の x87 の状態を状態の記憶の x87 の部分へ書く (x87 を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State
    /// - 後: abi::encode_x87 の内容を状態の記憶の abi::X87 から書く @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.machine
    /// - 失敗: 変えうる self.machine — 借りるだけで、範囲が無ければ書く前に失敗する (state_write と同じ)
    #[inline(never)]
    fn write_x87(&self, cpu: &Cpu) -> Result<(), Failure> {
        self.machine.state_write(abi::X87, &abi::encode_x87(cpu))
    }

    /// 状態の記憶の x87 の部分から `cpu` の x87 の状態を戻す (遅延した C1 は作る)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられないか、遅延した C1 の番号を知らなければ Failure::State (`cpu` は変えない)
    /// - 後: abi::decode_x87 で状態の記憶の x87 の状態を `cpu` へ戻す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: cpu
    /// - 失敗: 変えうる cpu — decode_x87 は書く前に全てを確かめる
    #[inline(never)]
    fn read_x87(&self, cpu: &mut Cpu) -> Result<(), Failure> {
        let mut x87 = [0; abi::X87_LEN];
        self.machine.state_read(abi::X87, &mut x87)?;
        abi::decode_x87(&x87, cpu).ok_or(Failure::State)
    }
}

impl RegionSource for Wasmi {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        self.machine.region()
    }
}

impl Loader<u32> for Wasmi {
    type Module = Block;
    type Error = Failure;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (module のバイト列)
    #[flux_rs::spec(fn(&mut Self, &Batch) -> Result<Vec<Block>, Failure>)]
    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Block>, Failure> {
        self.machine.instantiate(batch)
    }

    fn release(&mut self, _module: Block) {
        self.machine.release();
    }

    ///
    /// 篩型で絞らない: 個数はどの値でも (表の数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn held(&self) -> usize {
        self.machine.held()
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
    #[flux_rs::spec(fn(&mut Self, abi::Slot, u32, &Block) -> Result<(), Failure>)]
    fn link(&mut self, slot: abi::Slot, start: u32, module: &Block) -> Result<(), Failure> {
        self.machine.link(slot, &start.to_le_bytes(), *module)
    }

    fn unlink(&mut self) {
        self.machine.unlink();
    }
}

impl Engine for Wasmi {
    fn call<B: Backing>(&mut self, module: &Block, cpu: &mut Cpu, bus: &mut B, run: abi::Run, code: Running, chain: &Chain) -> Result<Called, Failure> {
        let bases = abi::Bases { tlb: 0, region: REGION_AT };
        self.machine.state_write(0, &abi::encode(cpu, bases))?;
        if run.sync.simd {
            self.write_simd(cpu)?;
        }
        if run.sync.x87 {
            self.write_x87(cpu)?;
        }
        let Outcome { code: number, fault, unlinked } = self.machine.run(*module, run.budget, bus, code, chain)?;
        let mut state = [0; abi::INTEGER_LEN];
        self.machine.state_read(0, &mut state)?;
        let returned = abi::decode(&state, cpu).ok_or(Failure::State)?;
        if run.sync.simd {
            self.read_simd(cpu)?;
        }
        if run.sync.x87 {
            self.read_x87(cpu)?;
        }
        Ok(Called { code: number, steps: returned.steps, optimized_steps: returned.optimized_steps, trap: returned.trap, fault, unlinked, running: returned.running })
    }
}
