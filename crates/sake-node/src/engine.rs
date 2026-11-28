//! 翻訳したブロックを V8 で動かす実行器。
//!
//! ブロックの module は JavaScript が `WebAssembly.Instance` にする。ブロックのメモリの import は
//! JavaScript を通して [`memory`] に、演算の import は [`crate::exports`] の helper に返ってくる。
//! [`memory`] がゲストのメモリに触れられるのは、[`JsEngine::call`] がブロックを呼んでいる間
//! だけである: その間だけ、呼び出しが受け取った `&mut B` を [`Lent`] として置き、返る前に外す。

use core::cell::{Cell, RefCell};

use sake_cpu::Cpu;
use sake_cpu::exec::{Bus, MemFault};
use sake_wasm::abi::{self, Span, Stored};
use sake_wasm::dispatch::{Called, Engine};

use crate::imports;

/// 受け渡しの領域の大きさ (abi の SCRATCH から先のバイト数と同じ)。
pub const SCRATCH_LEN: usize = 32;

/// ブロックの呼び出しの間だけ貸したゲストのメモリ。
#[derive(Clone, Copy)]
struct Lent {
    /// `&mut B` から作った指し先。
    bus: *mut (),
    /// `B` に戻してアクセスする関数。
    access: fn(*mut (), bool, u32, &mut [u8]) -> Result<(), MemFault>,
    /// 実行中のブロックの命令。
    code: Span,
}

thread_local! {
    static LENT: Cell<Option<Lent>> = const { Cell::new(None) };
    static FAULT: Cell<Option<MemFault>> = const { Cell::new(None) };
    /// メモリの import の受け渡しの領域。JavaScript がブロックの記憶との間で写す。
    pub static SCRATCH: RefCell<[u8; SCRATCH_LEN]> = const { RefCell::new([0; SCRATCH_LEN]) };
}

/// 貸した `bus` (型 `B`) でアクセスする。
fn access<B: Bus>(bus: *mut (), load: bool, addr: u32, data: &mut [u8]) -> Result<(), MemFault> {
    // SAFETY: `bus` は JsEngine::call が受け取った `&mut B` から作り、その呼び出しが返る前に
    // LENT から外す。呼び出しの間、`&mut B` そのものは使わない (ブロックを呼んでいるだけ)。
    // 一つのスレッドで、呼び返しは入れ子にならない (メモリの import はブロックを呼ばない) ので、
    // ここで作る参照は唯一である。
    let bus = unsafe { &mut *bus.cast::<B>() };
    if load { bus.load(addr, data) } else { bus.store(addr, data) }
}

/// ブロックのメモリの import (`load` なら読み、でなければ書く)。結果は `load` なら 0 か 1、
/// `store` なら [`Stored`] の番号。貸したメモリが無い (ブロックの呼び出しの外) なら -1。
pub fn memory(load: bool, addr: u32, len: u32) -> i32 {
    let Some(lent) = LENT.with(Cell::get) else { return -1 };
    let Some(len) = usize::try_from(len).ok().filter(|len| *len <= SCRATCH_LEN) else { return -1 };
    SCRATCH.with(|scratch| {
        let Ok(mut scratch) = scratch.try_borrow_mut() else { return -1 };
        let Some(data) = scratch.get_mut(..len) else { return -1 };
        let done = (lent.access)(lent.bus, load, addr, data);
        if let Err(fault) = done {
            FAULT.with(|cell| cell.set(Some(fault)));
        }
        let wide = u32::try_from(len).unwrap_or(u32::MAX);
        if load { i32::from(done.is_err()) } else { Stored::of(&done, addr, wide, lent.code).number() }
    })
}

/// 受け口の `jit_load`: `len` (1・2・4) バイトを読んだ値、失敗なら 1 << 32、約束に合わない
/// 呼び出しなら -1。
pub fn load_word(addr: u32, len: u32) -> i64 {
    if !matches!(len, 1 | 2 | 4) {
        return -1;
    }
    match memory(true, addr, len) {
        0 => SCRATCH.with(|scratch| {
            let Ok(scratch) = scratch.try_borrow() else { return -1 };
            let [b0, b1, b2, b3, ..] = *scratch;
            let word = u32::from_le_bytes([b0, b1, b2, b3]);
            let kept = 1u32.checked_shl(len.saturating_mul(8)).map_or(u32::MAX, |top| top.wrapping_sub(1));
            i64::from(word & kept)
        }),
        1 => 1 << 32,
        _ => -1,
    }
}

/// 受け口の `jit_store`: `value` の下位 `len` (1・2・4) バイトを書く。[`Stored`] の番号、約束に
/// 合わない呼び出しなら -1。
pub fn store_word(addr: u32, len: u32, value: u32) -> i32 {
    if !matches!(len, 1 | 2 | 4) {
        return -1;
    }
    let filled = SCRATCH.with(|scratch| {
        let Ok(mut scratch) = scratch.try_borrow_mut() else { return false };
        let Some(head) = scratch.get_mut(..4) else { return false };
        head.copy_from_slice(&value.to_le_bytes());
        true
    });
    if filled { memory(false, addr, len) } else { -1 }
}

/// V8 で動かす実行器。module は JavaScript の側の番号。
#[derive(Debug, Default)]
pub struct JsEngine;

impl<B: Bus> Engine<B> for JsEngine {
    type Module = i32;
    type Error = &'static str;

    fn instantiate(&mut self, wasm: &[u8]) -> Result<i32, &'static str> {
        let module = imports::instantiate(wasm);
        if module < 0 { Err("V8 がブロックの module を読み込めなかった") } else { Ok(module) }
    }

    fn call(&mut self, module: &i32, cpu: &mut Cpu, bus: &mut B, budget: u64, code: Span) -> Result<Called, &'static str> {
        let mut state = imports::State(abi::encode(cpu));
        FAULT.with(|cell| cell.set(None));
        let lent = Lent { bus: core::ptr::from_mut(bus).cast::<()>(), access: access::<B>, code };
        LENT.with(|cell| cell.set(Some(lent)));
        let number = imports::call(*module, &mut state, budget);
        LENT.with(|cell| cell.set(None));
        if number < 0 {
            return Err("V8 でブロックの実行が失敗した");
        }
        let returned = abi::decode(&state.0, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        Ok(Called { code: number, steps: returned.steps, trap: returned.trap, fault: FAULT.with(Cell::get) })
    }
}
