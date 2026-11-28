//! JavaScript から呼ぶ関数。
//!
//! 受け渡しの領域 (入力・出力・演算の引数と結果・メモリの受け渡し) はこの Wasm の記憶の中に
//! 置き、JavaScript は指し先を聞いてから読み書きする。どの領域も、JavaScript が触れるのは
//! Rust の関数を呼んでいない間か、その関数が求めた範囲だけである。

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering};

use sake::end::End;
use sake::run::{Options, Outcome, Reference, Speakers, run_with};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Stats, Translator};
use sake_wasm::adapter;

use crate::engine::{JsEngine, SCRATCH, load_word, memory, store_word};
use crate::host::JsHost;

/// ブロックから sake_node.wasm への、メモリのアクセスと演算の呼び出しの数 (sake_run ごと)。
static MEMORY_CALLS: AtomicU64 = AtomicU64::new(0);
static HELPER_CALLS: AtomicU64 = AtomicU64::new(0);

fn count(calls: &AtomicU64) {
    calls.fetch_add(1, Ordering::Relaxed);
}

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 受け口の演算の答え (掛け算と割り算の二語目を演算し直さない)。
    static PACKER: RefCell<adapter::Packer> = const { RefCell::new(adapter::Packer::new()) };
}

/// 入力の領域を `len` バイトにし、その先頭を返す (JavaScript が実行ファイルを書く)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_input(len: usize) -> *mut u8 {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.clear();
        input.resize(len, 0);
        input.as_mut_ptr()
    })
}

/// 出力の領域の先頭。
#[unsafe(no_mangle)]
pub extern "C" fn sake_output() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}

/// 出力の領域のバイト数。
#[unsafe(no_mangle)]
pub extern "C" fn sake_output_len() -> usize {
    OUTPUT.with(|output| output.borrow().len())
}

fn set_output(text: &str) {
    set_output_bytes(text.as_bytes());
}

fn set_output_bytes(bytes: &[u8]) {
    OUTPUT.with(|output| {
        let mut output = output.borrow_mut();
        output.clear();
        output.extend_from_slice(bytes);
    });
}

/// 受け口の module (sake_wasm::adapter) を出力の領域へ書き、そのバイト数を返す。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_adapter() -> usize {
    set_output_bytes(&adapter::module());
    sake_output_len()
}

/// 受け口の `jit_packed`: 演算の結果を詰めた語 (sake_wasm::adapter::packed)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_packed(index: u32, word: u32, a0: i32, a1: i32, a2: i32, a3: i32, a4: i32) -> i64 {
    if word == 0 {
        count(&HELPER_CALLS);
    }
    PACKER.with(|packer| packer.borrow_mut().packed(index, word, [a0, a1, a2, a3, a4]))
}

/// 受け口の `jit_load` (1・2・4 バイトの読み出し)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_load(addr: u32, len: u32) -> i64 {
    count(&MEMORY_CALLS);
    load_word(addr, len)
}

/// 受け口の `jit_store` (1・2・4 バイトの書き込み。`running` は書いたブロックの先頭)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_store(addr: u32, len: u32, value: u32, running: u32) -> i32 {
    count(&MEMORY_CALLS);
    store_word(addr, len, value, running)
}

/// メモリの import の受け渡しの領域。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_scratch() -> *mut u8 {
    SCRATCH.with(|scratch| scratch.as_ptr().cast::<u8>())
}

/// 受け口の `load_block`・`store_block` (1・2・4 でない長さ。受け渡しの領域を使う)。
/// `load` が 0 でなければ読み、でなければ先頭が `running` のブロックの書き込みとして書く。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_memory(load: u32, addr: u32, len: u32, running: u32) -> i32 {
    count(&MEMORY_CALLS);
    memory(load != 0, addr, len, running)
}

fn report(outcome: &Outcome, stats: Option<(Stats, usize, usize)>) -> String {
    let mut text = format!(
        "end {:?}\nsteps {}\ntime {}\npeak_guest_bytes {}\nmemory_calls {}\nhelper_calls {}\n",
        outcome.end,
        outcome.steps,
        outcome.time.nanos(),
        outcome.peak_guest_bytes,
        MEMORY_CALLS.load(Ordering::Relaxed),
        HELPER_CALLS.load(Ordering::Relaxed)
    );
    if let Some((stats, blocks, bytes)) = stats {
        text.push_str(&format!(
            "compiled {}\ninterpreted {}\ntranslated {}\ninvalidated {}\nflushes {}\nblocks {blocks}\nwasm_bytes {bytes}\n",
            stats.compiled, stats.interpreted, stats.translated, stats.invalidated, stats.flushes
        ));
    }
    text
}

/// 入力の領域の実行ファイルを、`translate` が 0 でなければ翻訳したブロックを V8 で動かして、
/// 0 なら参照実行器で、最大 `step_limit` 個の命令まで実行する。`speakers` が 1 ならゲストから音の
/// 装置を無くす (0 なら仮想の装置が一つ)。報告を出力の領域へ書き、
/// 終了コードを返す (終了しなかったら u32::MAX)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_run(translate: u32, step_limit: u64, speakers: u32) -> u32 {
    let exe = INPUT.with(|input| core::mem::take(&mut *input.borrow_mut()));
    MEMORY_CALLS.store(0, Ordering::Relaxed);
    HELPER_CALLS.store(0, Ordering::Relaxed);
    let mut host = JsHost::default();
    let speakers = match speakers {
        0 => Speakers::Virtual,
        1 => Speakers::None,
        _ => {
            set_output(&format!("error speakers {speakers}\n"));
            return u32::MAX;
        }
    };
    let options = Options { step_limit, speakers, ..Options::default() };
    let (outcome, stats) = if translate != 0 {
        let mut translator = Translator::new(JsEngine::default(), TargetProfile::OPTIMIZING, Limits::DEFAULT);
        let outcome = run_with(&mut host, &mut translator, &exe, options);
        (outcome, Some((translator.stats(), translator.blocks(), translator.bytes())))
    } else {
        (run_with(&mut host, &mut Reference, &exe, options), None)
    };
    set_output(&report(&outcome, stats));
    match outcome.end {
        End::Exited { code, .. } => code,
        End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Broken(_) | End::Limit(_) | End::Host(_) => u32::MAX,
    }
}
