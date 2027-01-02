//! JavaScript から呼ぶ関数。
//!
//! 受け渡しの領域 (入力・出力・演算の引数と結果・メモリの受け渡し) はこの Wasm の記憶の中に
//! 置き、JavaScript は指し先を聞いてから読み書きする。どの領域も、JavaScript が触れるのは
//! Rust の関数を呼んでいない間か、その関数が求めた範囲だけである。

use core::cell::{Cell, RefCell};
use core::num::NonZeroU64;
use std::ffi::CString;

use sake::end::End;
use sake::host::Clock as _;
use sake_drive::scenes::Scenes;
use sake::run::{CodePage, ExeName, Executor, Library, MachineFont, Metered, Options, Outcome, Pause, Program, Reference, Screen, Slice, Speakers, Wait};
use sake::session::{Advanced, Ended, Flow, Started};
use sake_num::{Absent, OrAbsent as _};
use sake_windows::{All, Session, run_program};
use sake_isa::Addr64;
use sake_jit::WideJit;
use sake_linux::abi::Abi;
use sake_linux::disk::{Executable, home_outside as linux_home};
use sake_linux::end::End as LinuxEnd;
use sake_linux::machine::{Arm64, I386, X64 as X64Machine};
use sake_linux::run::{Options as LinuxOptions, Outcome as LinuxOutcome};
use sake_linux::stack as linux;
use sake_mac::end::End as MacEnd;
use sake_mac::{home, run as mac};
use sake_mac::stack::Contents;
use sake_meter::capture::Capture;
use sake_meter::recorder::{NoAllocs, Recorder};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasm::abi::Import;
use sake_wasm::adapter;
use sake_wasm::float;
use sake_wasm::wide::dispatch::{Arch, Profile, WideTranslator};
use sake_ssa::x64::X64;

use sake_node_core::counts::Counts;

use crate::engine::{JsEngine, SCRATCH, load_word, memory, store_word, wide_compute, wide_memory};
use crate::host::{JsClock, JsHost, JsInput};
mod blocks;
mod measured;
mod saving;
use saving::Beside;
mod tracing;
mod driven;
mod program;
mod unix;
mod mounting;
mod translations;
use unix::{fresh, taken, wide_translator, wide_counts, settled};

/// 数 `calls` を一つ増やす。
fn count(calls: &Cell<u64>) {
    calls.set(calls.get().wrapping_add(1));
}

thread_local! {
    /// ブロックから sake_node.wasm への、メモリのアクセスと演算の呼び出しの数 (sake_run ごと)。
    static MEMORY_CALLS: Cell<u64> = const { Cell::new(0) };
    static HELPER_CALLS: Cell<u64> = const { Cell::new(0) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_mac か sake_run_linux の引数、または Windows の実行の指定の語 (sake_arguments が置く)。
    static ARGUMENTS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_linux と Windows の実行の標準入力 (sake_standard_input が置く)。
    static STANDARD_INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_linux の環境変数 (0 で区切る。sake_environment が置く)。
    static ENVIRONMENT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// ホストが置いた、翻訳器の印と前の実行の保存 (sake_translations が置く)。
    static GIVEN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 直前の実行の後の翻訳の保存 (頼まれていないか、64 ビットの翻訳でなければ空)。
    static KEPT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_mount の名前 (sake_mount_name が置く)。
    static MOUNT_NAME: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_linux の木に置く物 (sake_mount が足す)。
    static MOUNTS: RefCell<Vec<mounting::Mounted>> = const { RefCell::new(Vec::new()) };
    /// 直前の演算の結果の二語目 (受け口の `jit_high` が読む。掛け算と割り算を演算し直さない)。
    static HIGH: Cell<i64> = const { Cell::new(-1) };
    /// 直前の sake_run_profiled の記録 (sake_profile が出力の領域へ移す)。
    static PROFILE: RefCell<String> = const { RefCell::new(String::new()) };
    /// 次の sake_run_scenes の実行ファイルに添えるファイル (sake_beside が置く)。
    static BESIDE: RefCell<Vec<Beside>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_replay と sake_minimize が読む記録 (sake_recorded が置く) と、sake_record と sake_minimize の書いた記録 (sake_trace が移す)。
    static TRACE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_record か sake_replay を計測するか (sake_metered が置く)。
    static METER: Cell<tracing::Metering> = const { Cell::new(tracing::Metering::Off) };
    /// 次の実行の入力の台本 (sake_script が置く)。空なら台本は無い。
    static SCRIPT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の実行の時計を仮想にするか (sake_virtual_clock が置く)。
    static VIRTUAL_CLOCK: Cell<bool> = const { Cell::new(false) };
    /// 次の sake_run_profiled で引数を記録する API の型と、一つの API ごとの回数 (sake_capture が置く)。
    static CAPTURE: RefCell<(Vec<u8>, u32)> = const { RefCell::new((Vec::new(), 0)) };
}

/// 次の [`sake_run_profiled`] で引数と戻り値を記録する API の型 (`モジュール!名前` を `,` で区切る。`*` は
/// 何にでも合う) の領域を `len` バイトにし、その先頭を返す (JavaScript が UTF-8 で書く)。一つの API ごとに
/// `limit` 回まで記録する。
///
/// # 契約
/// - 後: 型の領域を 0 の `len` バイトにして回数を `limit` にし、その先頭を返す (次の sake_run_profiled が使って空にする) @test(a_profiled_v8_run_matches_the_plain_run_and_writes_a_profile)
#[unsafe(no_mangle)]
pub extern "C" fn sake_capture(len: usize, limit: u32) -> *mut u8 {
    CAPTURE.with(|capture| {
        let mut capture = capture.borrow_mut();
        capture.0.clear();
        capture.0.resize(len, 0);
        capture.1 = limit;
        capture.0.as_mut_ptr()
    })
}

/// 入力の領域を `len` バイトにし、その先頭を返す (JavaScript が実行ファイルを書く)。
///
/// # 契約
/// - 後: 入力の領域を 0 の `len` バイトにし、その先頭を返す (次に sake_input か sake_run を呼ぶまで JavaScript が書いてよい) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_input(len: usize) -> *mut u8 {
    INPUT.with(|input| fresh(input, len))
}

/// UTF-16 の単位一つを、名前の照合の大文字の表 (`sake::host::fold_unit`、Windows 実機の LCMAP_UPPERCASE と同じ表) で
/// 写す。JavaScript のホストが node:fs の名前を Windows と同じく大文字と小文字の違いを除いて照合するのに使う
/// (JavaScript の toLowerCase の表は Windows と違う)。16 ビットに収まらない値はそのまま返す。
///
/// # 契約
/// - 後: 16 ビットに収まれば `fold_unit` の写し、他は `unit` そのまま @test(node_names_are_matched_with_the_measured_upper_table)
#[unsafe(no_mangle)]
pub extern "C" fn sake_fold_unit(unit: u32) -> u32 {
    match u16::try_from(unit) {
        Ok(unit) => u32::from(sake::host::fold_unit(unit)),
        Err(_) => unit,
    }
}

/// 出力の領域の先頭。
///
/// # 契約
/// - 後: 出力の領域の先頭 (次に出力を書く関数を呼ぶまで読める) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_output() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}

/// 出力の領域のバイト数。
///
/// # 契約
/// - 後: 出力の領域のバイト数 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_output_len() -> usize {
    OUTPUT.with(|output| output.borrow().len())
}

/// 出力の領域を `text` のバイトにする。
fn set_output(text: &str) {
    set_output_bytes(text.as_bytes());
}

/// 出力の領域を `bytes` にする。
fn set_output_bytes(bytes: &[u8]) {
    OUTPUT.with(|output| {
        let mut output = output.borrow_mut();
        output.clear();
        output.extend_from_slice(bytes);
    });
}

/// 演算 `import` の口の答え: 一語目を返し、二語目を `jit_high` のために覚える。
fn answer(import: Import, args: &[i32]) -> i64 {
    HELPER_CALLS.with(count);
    let [low, high] = adapter::answer(import, args);
    HIGH.with(|slot| slot.set(high));
    low
}

/// 演算ごとの口 (`sake_jit_<演算の名前>`、sake_wasm::adapter::host_name)。引数は演算の import と同じ。
macro_rules! arith {
    ($($name:ident => $import:ident ($($arg:ident),*);)*) => {
        $(
            #[doc = concat!("受け口の `", stringify!($name), "` の口。")]
            #[unsafe(no_mangle)]
            pub extern "C" fn $name($($arg: i32),*) -> i64 {
                answer(Import::$import, &[$($arg),*])
            }
        )*
    };
}

arith! {
    sake_jit_add => Add(a0, a1, a2, a3);
    sake_jit_sub => Sub(a0, a1, a2, a3);
    sake_jit_logic => Logic(a0, a1);
    sake_jit_inc => Inc(a0, a1);
    sake_jit_dec => Dec(a0, a1);
    sake_jit_neg => Neg(a0, a1);
    sake_jit_shift => Shift(a0, a1, a2, a3, a4);
    sake_jit_double_shift => DoubleShift(a0, a1, a2, a3, a4);
    sake_jit_muldiv => MulDiv(a0, a1, a2, a3, a4);
    sake_jit_imul_truncating => ImulTruncating(a0, a1, a2);
    sake_jit_bit_scan => BitScan(a0, a1, a2);
    sake_jit_bit_test => BitTest(a0);
    sake_jit_cond => Cond(a0, a1);
    sake_jit_popped => Popped(a0, a1);
    sake_jit_pushed => Pushed(a0);
}

/// 実行の結果 `outcome` と、翻訳したなら翻訳の数 `stats` を一行に一つずつ書いた報告。
fn report(outcome: &Outcome, stats: Option<Counts>) -> String {
    let mut text = format!(
        "end {:?}\nsteps {}\ntime {}\npeak_guest_bytes {}\nmemory_calls {}\nhelper_calls {}\n",
        outcome.end,
        outcome.steps,
        outcome.time.nanos(),
        outcome.peak_guest_bytes,
        MEMORY_CALLS.with(Cell::get),
        HELPER_CALLS.with(Cell::get)
    );
    text.push_str(&stats_lines(stats));
    text
}

/// 翻訳したなら、翻訳の数 `stats` を一行に一つずつ書いたもの。翻訳していなければ空。
fn stats_lines(stats: Option<Counts>) -> String {
    let Some(Counts { stats, blocks, bytes }) = stats else { return String::new() };
    format!(
        "compiled {}\ninterpreted {}\ntranslated {}\ninvalidated {}\nflushes {}\nfused {}\nblock_calls {}\nblocks {blocks}\nwasm_bytes {bytes}\n",
        stats.compiled, stats.interpreted, stats.translated, stats.invalidated, stats.flushes, stats.fused, stats.calls
    )
}

/// 結果 `outcome` の報告を出力の領域へ書き、終了コード (終了しなかったら u32::MAX) を返す。
fn reported(outcome: &Outcome, stats: Option<Counts>) -> u32 {
    set_output(&report(outcome, stats));
    match outcome.end {
        End::Exited { code, .. } => code,
        End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Broken(_) | End::Limit(_) | End::Host(_) => u32::MAX,
    }
}

/// 番号 `speakers` の音の装置 (0 なら仮想の装置が一つ、1 なら無い) と、番号 `code_page` の ANSI コードページの設定。
fn options(step_limit: u64, speakers: u32, code_page: u32) -> Result<Options, String> {
    let speakers = match speakers {
        0 => Speakers::Virtual,
        1 => Speakers::None,
        _ => return Err(format!("error speakers {speakers}\n")),
    };
    let code_page = CodePage::from_name(&code_page.to_string()).ok_or_else(|| format!("error codepage {code_page}\n"))?;
    Ok(Options { step_limit, speakers, code_page, ..Options::default() })
}

/// 番号 `translate` の、32 ビットの翻訳の形 (参照実行器なら `None`)。
fn target(translate: u32) -> Result<Option<TargetProfile>, String> {
    match translate {
        0 => Ok(None),
        1 => Ok(Some(TargetProfile::V8)),
        2 => Ok(Some(TargetProfile::BASELINE)),
        _ => Err(format!("error translate {translate}\n")),
    }
}

/// Windows の実行の翻訳の実行器: 32 ビットのブロックと x64 のブロックを、どちらも V8 で動かす。
type Windows = sake_jit::Dual<JsEngine<u32>, JsEngine<Addr64>>;

/// 32 ビットの翻訳の形 `profile` の実行器。x64 の翻訳は、全てを初めから訳す形には全てを初めから訳し、他は製品の形にする。
fn translator(profile: TargetProfile) -> Result<Windows, String> {
    let wide = if profile == TargetProfile::BASELINE { Profile { translate_after: 0, ..Profile::OPTIMIZING } } else { Profile::OPTIMIZING };
    let narrow = sake_jit::Jit(Translator::new(JsEngine::new(), profile, Limits::DEFAULT));
    Ok(sake_jit::Dual { narrow, x64: wide_translator::<X64>(wide)? })
}

/// 32 ビットの翻訳の数と、置いているブロックの数とバイト数。
fn narrow_counts(jit: &sake_jit::Jit<JsEngine<u32>>) -> Counts {
    Counts { stats: jit.stats(), blocks: jit.blocks(), bytes: jit.bytes() }
}

/// 翻訳の数と、置いているブロックの数とバイト数 (32 ビットと x64 の和)。
fn counted(translator: &Windows) -> Counts {
    let (narrow, x64) = (&translator.narrow, &translator.x64);
    narrow_counts(narrow).plus(&wide_counts(x64))
}

