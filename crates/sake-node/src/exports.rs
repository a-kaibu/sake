//! JavaScript から呼ぶ関数。
//!
//! 受け渡しの領域 (入力・出力・演算の引数と結果・メモリの受け渡し) はこの Wasm の記憶の中に
//! 置き、JavaScript は指し先を聞いてから読み書きする。どの領域も、JavaScript が触れるのは
//! Rust の関数を呼んでいない間か、その関数が求めた範囲だけである。

use core::cell::RefCell;

use sake::end::End;
use sake::run::{Options, Outcome, Reference, run_with};
use sake_wasm::TargetProfile;
use sake_wasm::abi::Import;
use sake_wasm::dispatch::{Limits, Stats, Translator};
use sake_wasm::helpers;

use crate::engine::{JsEngine, SCRATCH, memory};
use crate::host::JsHost;

/// 演算の import の引数と結果の数の上限。
const ARGS_LEN: usize = 8;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ARGS: RefCell<[i32; ARGS_LEN]> = const { RefCell::new([0; ARGS_LEN]) };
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
    OUTPUT.with(|output| {
        let mut output = output.borrow_mut();
        output.clear();
        output.extend_from_slice(text.as_bytes());
    });
}

/// メモリの import の受け渡しの領域。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_scratch() -> *mut u8 {
    SCRATCH.with(|scratch| scratch.as_ptr().cast::<u8>())
}

/// 演算の import の引数と結果の領域 (i32 が ARGS_LEN 個)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_args() -> *mut i32 {
    ARGS.with(|args| args.as_ptr().cast::<i32>())
}

/// import の数。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_imports() -> u32 {
    u32::try_from(Import::ALL.len()).unwrap_or(0)
}

/// `index` 番目の import の名前を出力の領域へ書き、引数の数と結果の数 (結果の数 × 256 を足す)
/// を返す。無い番号なら 0 で、出力は空。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_import(index: u32) -> u32 {
    let Some(import) = usize::try_from(index).ok().and_then(|index| Import::ALL.get(index)) else {
        set_output("");
        return 0;
    };
    set_output(import.name());
    let (params, results) = import.arity();
    u32::from(params) | (u32::from(results) << 8)
}

/// ブロックのメモリの import。`load` が 0 でなければ読み、でなければ書く。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_memory(load: u32, addr: u32, len: u32) -> i32 {
    memory(load != 0, addr, len)
}

/// `index` 番目の演算の import を、引数の領域の値で呼び、結果を同じ領域の先頭へ書く。
/// 0 で成功、負なら約束に合わない呼び出し。
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_helper(index: u32) -> i32 {
    let Some(import) = usize::try_from(index).ok().and_then(|index| Import::ALL.get(index)).copied() else { return -1 };
    let (params, results) = import.arity();
    ARGS.with(|args| {
        let Ok(mut args) = args.try_borrow_mut() else { return -1 };
        let Some(given) = args.get(..usize::from(params)).map(<[i32]>::to_vec) else { return -1 };
        let Some(out) = args.get_mut(..usize::from(results)) else { return -1 };
        if helpers::call(import, &given, out).is_ok() { 0 } else { -1 }
    })
}

fn report(outcome: &Outcome, stats: Option<(Stats, usize, usize)>) -> String {
    let mut text = format!("end {:?}\nsteps {}\ntime {}\npeak_guest_bytes {}\n", outcome.end, outcome.steps, outcome.time.nanos(), outcome.peak_guest_bytes);
    if let Some((stats, blocks, bytes)) = stats {
        text.push_str(&format!(
            "compiled {}\ninterpreted {}\ntranslated {}\ninvalidated {}\nflushes {}\nblocks {blocks}\nwasm_bytes {bytes}\n",
            stats.compiled, stats.interpreted, stats.translated, stats.invalidated, stats.flushes
        ));
    }
    text
}

/// 入力の領域の実行ファイルを、`translate` が 0 でなければ翻訳したブロックを V8 で動かして、
/// 0 なら参照実行器で、最大 `step_limit` 個の命令まで実行する。報告を出力の領域へ書き、
/// 終了コードを返す (終了しなかったら u32::MAX)。
#[unsafe(no_mangle)]
pub extern "C" fn sake_run(translate: u32, step_limit: u64) -> u32 {
    let exe = INPUT.with(|input| core::mem::take(&mut *input.borrow_mut()));
    let mut host = JsHost::default();
    let options = Options { step_limit, ..Options::default() };
    let (outcome, stats) = if translate != 0 {
        let mut translator = Translator::new(JsEngine, TargetProfile::BASELINE, Limits::DEFAULT);
        let outcome = run_with(&mut host, &mut translator, &exe, options);
        (outcome, Some((translator.stats(), translator.blocks(), translator.bytes())))
    } else {
        (run_with(&mut host, &mut Reference, &exe, options), None)
    };
    set_output(&report(&outcome, stats));
    match outcome.end {
        End::Exited { code, .. } => code,
        End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Broken(_) | End::Limit(_) | End::Host(_) => u32::MAX,
    }
}
