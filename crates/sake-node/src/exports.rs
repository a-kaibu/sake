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
use sake::host::scenes::Scenes;
use sake::run::{CodePage, ExeName, Executor, Library, MachineFont, Metered, Options, Outcome, Pause, Program, Reference, Screen, Slice, Speakers, Wait};
use sake::session::{Advanced, Ended, Flow, Started};
use sake_num::{Absent, OrAbsent as _};
use sake_windows::{All, Session, run_program, run_with};
use sake_isa::Addr64;
use sake_jit::WideJit;
use sake_linux::abi::Abi;
use sake_linux::disk::{Executable, home as linux_home};
use sake_linux::end::End as LinuxEnd;
use sake_linux::machine::{Arm64, I386};
use sake_linux::run::{Options as LinuxOptions, Outcome as LinuxOutcome};
use sake_linux::stack as linux;
use sake_mac::end::End as MacEnd;
use sake_mac::{home, run as mac};
use sake_mac::stack::Contents;
use sake_meter::capture::Capture;
use sake_meter::recorder::{NoAllocs, Recorder};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_meter::jit::Stats;
use sake_wasm::abi::Import;
use sake_wasm::adapter;
use sake_wasm::float;
use sake_wasm::wide::dispatch::{Arch, Profile, WideTranslator};
use sake_ssa::x64::X64;

use crate::engine::{JsEngine, SCRATCH, load_word, memory, store_word, wide_compute, wide_memory};
use crate::host::{JsClock, JsHost, JsInput};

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
    /// 次の sake_run_mac か sake_run_linux の引数 (sake_arguments が置く)。
    static ARGUMENTS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_linux の標準入力 (sake_standard_input が置く)。
    static STANDARD_INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 直前の演算の結果の二語目 (受け口の `jit_high` が読む。掛け算と割り算を演算し直さない)。
    static HIGH: Cell<i64> = const { Cell::new(-1) };
    /// 直前の sake_run_profiled の記録 (sake_profile が出力の領域へ移す)。
    static PROFILE: RefCell<String> = const { RefCell::new(String::new()) };
    /// 次の sake_run_scenes の実行ファイルに添えるファイル (sake_beside が置く)。
    static BESIDE: RefCell<Vec<Beside>> = const { RefCell::new(Vec::new()) };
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
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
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
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
pub extern "C" fn sake_input(len: usize) -> *mut u8 {
    INPUT.with(|input| fresh(input, len))
}

/// UTF-16 の単位一つを、名前の照合の大文字の表 (`sake::host::fold_unit`、Windows 実機の LCMAP_UPPERCASE と同じ表) で
/// 写す。JavaScript のホストが node:fs の名前を Windows と同じく大文字と小文字の違いを除いて照合するのに使う
/// (JavaScript の toLowerCase の表は Windows と違う)。16 ビットに収まらない値はそのまま返す。
///
/// 篩型で絞らない: JavaScript は 32 ビットの全ての値を渡しうる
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
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
pub extern "C" fn sake_output() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}

/// 出力の領域のバイト数。
///
/// # 契約
/// - 後: 出力の領域のバイト数 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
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

/// 受け口の module (sake_wasm::adapter) を出力の領域へ書き、そのバイト数を返す。
///
/// # 契約
/// - 後: 受け口の module を出力の領域へ書き、そのバイト数を返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
pub extern "C" fn sake_jit_adapter() -> usize {
    set_output_bytes(&adapter::module());
    sake_output_len()
}

/// つなぎの module (sake_wasm::chain) を出力の領域へ書き、そのバイト数を返す。
///
/// # 契約
/// - 後: つなぎの module を出力の領域へ書き、そのバイト数を返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
pub extern "C" fn sake_jit_chain() -> usize {
    set_output_bytes(&sake_wasm::chain::module());
    sake_output_len()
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

/// 受け口の `jit_float`: 80 ビットの値の x87 の計算 ([`sake_wasm::float`]) の値。残りは `jit_high` が返す。
///
/// # 契約
/// - 後: 演算の番号 `op`、制御語 `control`、二つの値 (仮数、符号と指数) の計算の値。二語目を jit_high のために覚え、演算の呼び出しの数を一つ増やす @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 引数はどの値でも (知らない番号なら断る答え)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_float(op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32) -> i64 {
    HELPER_CALLS.with(count);
    let float::Answer { value, meta } = float::answer([op, control], [(a, a_exponent), (b, b_exponent)]);
    HIGH.with(|slot| slot.set(i64::from(meta)));
    value.cast_signed()
}

/// 受け口の `jit_high`: 直前の演算の結果の二語目。
///
/// # 契約
/// - 後: 直前の演算の答えの二語目 (まだ無ければ -1) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
pub extern "C" fn sake_jit_high() -> i64 {
    HIGH.with(Cell::get)
}

/// 受け口の `jit_load` (1・2・4 バイトの読み出し)。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、load_word の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
pub extern "C" fn sake_jit_load(addr: u32, len: u32) -> i64 {
    MEMORY_CALLS.with(count);
    load_word(addr, len)
}

/// 受け口の `jit_store` (1・2・4 バイトの書き込み。`running` は書いたブロックの先頭)。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、store_word の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
pub extern "C" fn sake_jit_store(addr: u32, len: u32, value: u32, running: u32) -> i32 {
    MEMORY_CALLS.with(count);
    store_word(addr, len, value, running)
}

/// メモリの import の受け渡しの領域。
///
/// # 契約
/// - 後: メモリの import の受け渡しの領域の先頭 (SCRATCH_LEN バイト) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
pub extern "C" fn sake_jit_scratch() -> *mut u8 {
    SCRATCH.with(|scratch| scratch.as_ptr().cast::<u8>())
}

/// 受け口の `load_block`・`store_block` (1・2・4 でない長さ。受け渡しの領域を使う)。
/// `load` が 0 でなければ読み、でなければ先頭が `running` のブロックの書き込みとして書く。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、memory (`load` が 0 でなければ読む) の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
pub extern "C" fn sake_jit_memory(load: u32, addr: u32, len: u32, running: u32) -> i32 {
    MEMORY_CALLS.with(count);
    memory(load != 0, addr, len, running)
}

/// 64 ビットのブロックの受け口の `jit_wide_memory`。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、wide_memory (`load` が 0 でなければ読む) の答えを返す @test(every_mac_program_on_node_ends_as_on_macos)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番地はどの値でも (64 ビットで回る)
pub extern "C" fn sake_jit_wide_memory(load: u32, addr: u64, len: u32, running: u64) -> i32 {
    MEMORY_CALLS.with(count);
    wide_memory(load != 0, addr, len, running)
}

/// 64 ビットのブロックの受け口の `jit_wide_compute`。知らない演算の番号なら trap する。
///
/// # 契約
/// - 後: 演算の呼び出しの数を一つ増やし、wide_compute の答えを返す @test(a_wide_product_on_node_is_computed_by_the_host)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 引数はどの値でも (知らない番号は trap する)
pub extern "C" fn sake_jit_wide_compute(code: u32, a: u64, b: u64, c: u64) -> u64 {
    HELPER_CALLS.with(count);
    match wide_compute(code, a, b, c) {
        Some(answer) => answer,
        None => core::arch::wasm32::unreachable(),
    }
}

/// 実行の結果 `outcome` と、翻訳したなら翻訳の数 `stats` を一行に一つずつ書いた報告。
fn report(outcome: &Outcome, stats: Option<(Stats, usize, usize)>) -> String {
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
fn stats_lines(stats: Option<(Stats, usize, usize)>) -> String {
    let Some((stats, blocks, bytes)) = stats else { return String::new() };
    format!(
        "compiled {}\ninterpreted {}\ntranslated {}\ninvalidated {}\nflushes {}\nblock_calls {}\nblocks {blocks}\nwasm_bytes {bytes}\n",
        stats.compiled, stats.interpreted, stats.translated, stats.invalidated, stats.flushes, stats.calls
    )
}

/// 入力の領域の実行ファイルを、`translate` が 0 でなければ翻訳したブロックを V8 で動かして、
/// 0 なら参照実行器で、最大 `step_limit` 個の命令まで実行する。`speakers` が 1 ならゲストから音の
/// 装置を無くす (0 なら仮想の装置が一つ)。`code_page` は ANSI コードページの番号 (932 か 1252)。`bench` が 0 でなければ、ゲストの標準出力の `BENCH-WAIT` の行に
/// 答えてクリックする ([`sake::host::bench`])。報告を出力の領域へ書き、
/// 終了コードを返す (終了しなかったら u32::MAX)。
///
/// # 契約
/// - 後: 入力の領域の実行ファイルを、`translate` が 1 なら製品の形の V8 の翻訳で、2 なら baseline だけの V8 の翻訳で、0 なら参照実行器で最大 `step_limit` 個の命令まで動かし、報告を出力の領域へ書いて終了コード (終了しなかったら u32::MAX) を返す。入力の領域は空になる。`bench` が 0 でなければベンチの台本の駆動を入力の機器にし、台本の終わり (`BENCH-END`) で止めたら 0 を返す。`translate` が 0・1・2 でも `speakers` が 0・1 でも `code_page` が 932・1252 でもなければ誤りの報告を書いて u32::MAX @test(the_node_host_matches_windows_with_v8_compiled_blocks) @test(baseline_v8_blocks_match_the_reference) @test(the_input_scenario_on_node_matches_windows)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_run(translate: u32, step_limit: u64, speakers: u32, bench: u32, code_page: u32) -> u32 {
    execute(translate, step_limit, speakers, bench, code_page, Record::Off)
}

/// [`sake_run`] と同じく実行し、プロファイラーの記録 (sake-meter の "sake-prof 2" の形) を取る。
/// `every` が 0 でなければ、その命令の数ごとにゲストの呼び出しの連なりの標本を取る。記録は
/// [`sake_profile`] が出力の領域へ移す。時間は JavaScript の単調な時計 (`host_now`) で計る。確保の数は
/// 数えない (ネイティブの `sake prof run` が数える)。
///
/// # 契約
/// - 後: sake_run と同じ実行・報告・終了コード。段・API・kome の操作・ゲストの関数の枠と、出来事・ブロック・数・実装していない import の記録 (直前の sake_capture の型の API は引数と戻り値も) を、次の sake_profile まで持つ @test(a_profiled_v8_run_matches_the_plain_run_and_writes_a_profile)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_run_profiled(translate: u32, step_limit: u64, speakers: u32, bench: u32, every: u64, code_page: u32) -> u32 {
    execute(translate, step_limit, speakers, bench, code_page, Record::On(NonZeroU64::new(every)))
}

/// 直前の [`sake_run_profiled`] の記録を出力の領域へ移し、そのバイト数を返す。
///
/// # 契約
/// - 後: 直前の sake_run_profiled の記録 (無ければ空) を出力の領域へ書き、持っていた記録を空にして、そのバイト数を返す @test(a_profiled_v8_run_matches_the_plain_run_and_writes_a_profile)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
pub extern "C" fn sake_profile() -> usize {
    let text = PROFILE.with(|profile| core::mem::take(&mut *profile.borrow_mut()));
    set_output(&text);
    text.len()
}

/// 記録を取るか。
#[derive(Clone, Copy, Debug)]
enum Record {
    /// 取らない。
    Off,
    /// 取る。標本の間隔 (取らないなら `None`)。
    On(Option<NonZeroU64>),
}

/// `executor` で実行し、`record` が取るなら記録を [`PROFILE`] へ置く。
#[flux_rs::spec(fn<X>(&mut JsHost, X, &[u8], Options, Record) -> Outcome)]
fn measured<X: Executor>(host: &mut JsHost, executor: X, exe: &[u8], options: Options, record: Record) -> Outcome {
    match record {
        Record::Off => {
            let mut executor = executor;
            run_with(host, &mut executor, exe, options)
        }
        Record::On(every) => {
            let (patterns, limit) = CAPTURE.with(|capture| core::mem::take(&mut *capture.borrow_mut()));
            let capture = if patterns.is_empty() { Capture::none() } else { Capture::new(&String::from_utf8_lossy(&patterns), limit) };
            let mut metered = Metered { inner: executor, meter: Recorder::new(JsClock, NoAllocs, every).with_capture(capture) };
            let outcome = run_with(host, &mut metered, exe, options);
            let text = metered.meter.finish().write();
            PROFILE.with(|profile| *profile.borrow_mut() = text);
            outcome
        }
    }
}

/// [`sake_run`] と [`sake_run_profiled`] の中身。
fn execute(translate: u32, step_limit: u64, speakers: u32, bench: u32, code_page: u32, record: Record) -> u32 {
    let exe = INPUT.with(taken);
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let mut host = if bench != 0 { JsHost::with_bench() } else { JsHost::default() };
    let chosen = options(step_limit, speakers, code_page).and_then(|options| Ok((options, target(translate)?)));
    let Some((options, profile)) = settled(chosen) else { return u32::MAX };
    let (outcome, stats) = if let Some(profile) = profile {
        let Some(mut translator) = settled(translator(profile)) else { return u32::MAX };
        let outcome = measured(&mut host, &mut translator, &exe, options, record);
        (outcome, Some(counted(&translator)))
    } else {
        (measured(&mut host, Reference, &exe, options, record), None)
    };
    // ベンチは台本の終わり (`BENCH-END`) でホストが止める。それは成功。
    if bench != 0 && matches!(outcome.end, End::Halted) {
        set_output(&report(&outcome, stats));
        return 0;
    }
    reported(&outcome, stats)
}

/// 結果 `outcome` の報告を出力の領域へ書き、終了コード (終了しなかったら u32::MAX) を返す。
fn reported(outcome: &Outcome, stats: Option<(Stats, usize, usize)>) -> u32 {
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
        1 => Ok(Some(TargetProfile::OPTIMIZING)),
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

/// 翻訳の数と、置いているブロックの数とバイト数 (32 ビットと x64 の和)。
fn counted(translator: &Windows) -> (Stats, usize, usize) {
    let (narrow, x64) = (&translator.narrow, &translator.x64);
    let (stats, blocks, bytes) = wide_counts(x64);
    (narrow.stats().plus(&stats), narrow.blocks().saturating_add(blocks), narrow.bytes().saturating_add(bytes))
}

/// `session` を、命令の数が `at` に達する (その後の、最初の実行権の切れ目) まで進める。画面と音は [`JsHost`] が捨てるものなので、取り出して捨てる。
fn advanced<X: Executor>(mut session: Session<JsHost, X>, at: u64) -> Advanced<JsHost, X, All> {
    loop {
        while session.output().is_some() {}
        let steps = at.saturating_sub(session.status().steps);
        match session.advance(Slice { steps, wait: Wait::Sleep }) {
            Advanced::Ended(ended) => return Advanced::Ended(ended),
            Advanced::Paused(mut paused, Pause::Budget) => {
                while paused.output().is_some() {}
                return Advanced::Paused(paused, Pause::Budget);
            }
            Advanced::Paused(paused, Pause::Backlog | Pause::Idle { .. }) => session = paused,
        }
    }
}

/// 入力の領域の実行ファイルを [`sake_run`] と同じく始め、`at` 個の命令を実行した所で実行の全体を保存し ([`Session::save`])、そこで止める。
///
/// # 契約
/// - 後: 保存を出力の領域へ書いて 0 を返す。保存する前に終わるか、保存できないか、番号が使えなければ、理由を書いて u32::MAX を返す。入力の領域は空になる @test(a_run_saved_on_node_goes_on_in_another_process) @test(a_run_that_ends_before_the_save_is_refused_on_node)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_save(translate: u32, step_limit: u64, speakers: u32, code_page: u32, at: u64) -> u32 {
    let exe = INPUT.with(taken);
    let saved = options(step_limit, speakers, code_page).and_then(|options| match target(translate)? {
        Some(profile) => saved_at(&mut translator(profile)?, &exe, options, at),
        None => saved_at(Reference, &exe, options, at),
    });
    let Some(saved) = settled(saved) else { return u32::MAX };
    set_output_bytes(&saved);
    0
}

/// `exe` を `executor` で始め、`at` 個の命令を実行した所の保存。
fn saved_at<X: Executor>(executor: X, exe: &[u8], options: Options, at: u64) -> Result<Vec<u8>, String> {
    let ended = |ended: Ended<JsHost>| format!("error ended {:?}\n", ended.outcome.end);
    let session = match Session::start(JsHost::default(), executor, exe, options, Flow::default()) {
        Started::Running(session) => session,
        Started::Ended(early) => return Err(ended(early)),
    };
    let mut session = match advanced(session, at) {
        Advanced::Paused(session, _) => session,
        Advanced::Ended(early) => return Err(ended(early)),
    };
    let saved = session.save().map_err(|error| format!("error save {error:?}\n"));
    // 止めて、開いたファイルをホストへ返す。
    drop(session.cancel());
    saved
}

/// 入力の領域の保存 ([`sake_save`] か、他のホストの [`Session::save`]) の続きを、終わるまで動かす。`translate` は [`sake_run`] と同じ。
///
/// # 契約
/// - 後: 続きを終わるまで動かし、sake_run と同じ報告 (命令の数は初めからの数) を出力の領域へ書いて終了コードを返す。開けない保存か、使えない番号なら、理由を書いて u32::MAX を返す。入力の領域は空になる @test(a_run_saved_on_node_goes_on_in_another_process) @test(a_run_that_ends_before_the_save_is_refused_on_node)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_open(translate: u32) -> u32 {
    let saved = INPUT.with(taken);
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let ran = target(translate).and_then(|profile| {
        let Some(profile) = profile else { return Ok((resumed(Reference, &saved)?, None)) };
        let mut translator = translator(profile)?;
        let outcome = resumed(&mut translator, &saved)?;
        Ok((outcome, Some(counted(&translator))))
    });
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    reported(&outcome, stats)
}

/// 保存 `saved` の続きを `executor` で終わるまで動かした結果。
fn resumed<X: Executor>(executor: X, saved: &[u8]) -> Result<Outcome, String> {
    let mut session = Session::open(JsHost::default(), executor, saved, &[], Flow::default()).map_err(|(error, _)| format!("error open {error:?}\n"))?;
    loop {
        match advanced(session, u64::MAX) {
            Advanced::Paused(paused, _) => session = paused,
            Advanced::Ended(ended) => return Ok(ended.outcome),
        }
    }
}

/// 実行ファイルに添えるファイル。
#[derive(Debug)]
struct Beside {
    /// 機械のフォントか (偽なら実行ファイルと同じディレクトリの DLL)。
    font: bool,
    /// 名前の UTF-8 のバイト数。
    name: usize,
    /// 名前に中身を続けたもの。
    bytes: Vec<u8>,
}

impl Beside {
    /// 名前と中身。
    ///
    /// # 契約
    /// - 拒む: 名前が UTF-8 でなければ `None`
    /// - 後: 名前と、その後ろの中身 @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    fn parts(&self) -> Option<(&str, &[u8])> {
        let (name, bytes) = self.bytes.split_at_checked(self.name)?;
        Some((core::str::from_utf8(name).ok()?, bytes))
    }
}

/// 次の [`sake_run_scenes`] の実行ファイルに添えるファイルを一つ足し、名前 `name` バイトと中身 `len` バイトを続けて書く領域の先頭を
/// 返す (JavaScript が書く)。`font` が 0 なら実行ファイルと同じディレクトリの DLL、他なら機械のフォント。
///
/// # 契約
/// - 後: 0 で埋めた領域を持つファイルを一つ足し、その先頭を返す (次の sake_run_scenes が使って空にする) @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
pub extern "C" fn sake_beside(font: u32, name: usize, len: usize) -> *mut u8 {
    BESIDE.with(|beside| {
        let mut bytes = vec![0; name.saturating_add(len)];
        let at = bytes.as_mut_ptr();
        beside.borrow_mut().push(Beside { font: font != 0, name, bytes });
        at
    })
}

/// 入力の領域の実行ファイルを、体験版の場面の台本 ([`Scenes`]) に従って、仮想の時計と V8 の翻訳で動かし、台本の報告
/// ([`Scenes::report`]) を出力の領域へ書く。引数の領域 ([`sake_arguments`]) は、実行ファイルの名前・ANSI コードページの番号・画面の大きさ
/// (`1024x768` など)・台本を 0 で区切ったもの。DLL と機械のフォントは [`sake_beside`] で添える。
///
/// # 契約
/// - 後: 台本が終わるか、実行が終わるか、`step_limit` 個の命令に達するまで動かし、報告を出力の領域へ書いて 0 を返す。引数が使えなければ理由を書いて u32::MAX を返す。入力・引数・添えるファイルの領域は空になる @test(a_scene_program_on_node_reports_the_same_as_the_native_host) @test(a_scene_program_that_is_not_one_is_refused_on_node)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_run_scenes(step_limit: u64) -> u32 {
    let exe = INPUT.with(taken);
    let words = ARGUMENTS.with(taken);
    let beside = BESIDE.with(|beside| core::mem::take(&mut *beside.borrow_mut()));
    let (text, code) = match played(&exe, &words, &beside, step_limit) {
        Ok(report) => (report, 0),
        Err(why) => (why, u32::MAX),
    };
    set_output(&text);
    code
}

/// [`sake_run_scenes`] の中身。
///
/// # 契約
/// - 拒む: 引数が UTF-8 の四つの語でないか、名前・コードページ・画面の大きさ・台本・添えるファイルの名前のどれかが使えなければ理由 @test(a_scene_program_that_is_not_one_is_refused_on_node)
/// - 後: 動かした台本の報告 @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
///
/// 篩型で絞らない: 切れ端と数はどの値でも (使えないものは断る)
fn played(exe: &[u8], words: &[u8], beside: &[Beside], step_limit: u64) -> Result<String, String> {
    let words = core::str::from_utf8(words).map_err(|error| format!("引数が UTF-8 でない: {error}"))?;
    let [name, code_page, screen, program] = words.split('\0').collect::<Vec<_>>().try_into().map_err(|words: Vec<&str>| format!("引数の数が 4 でない: {}", words.len()))?;
    let name = ExeName::new(name).ok_or_else(|| format!("実行ファイルの名前 {name}"))?;
    let code_page = CodePage::from_name(code_page).ok_or_else(|| format!("コードページ {code_page}"))?;
    let screen = Screen::from_name(screen).ok_or_else(|| format!("画面の大きさ {screen}"))?;
    let scenes = Scenes::read(program)?;
    let (mut libraries, mut fonts) = (Vec::new(), Vec::new());
    for file in beside {
        let (name, bytes) = file.parts().ok_or("添えるファイルの名前が UTF-8 でない")?;
        if file.font {
            fonts.push(MachineFont { name, bytes });
        } else {
            libraries.push(Library { name, bytes: bytes.into() });
        }
    }
    let program = Program::exe(exe).with_libraries(&libraries).with_fonts(&fonts).named(name);
    let mut host = JsHost::with_scenes(scenes);
    let mut translator = translator(TargetProfile::OPTIMIZING)?;
    let outcome = run_program(&mut host, &mut translator, program, Options { step_limit, code_page, screen, ..Options::default() });
    host.scenes().map(|scenes| scenes.report(&outcome.end, outcome.steps)).ok_or_else(|| "場面の台本が無い".to_owned())
}

/// 次の [`sake_run_mac`] か [`sake_run_linux`] か [`sake_run_scenes`] の引数の領域を `len` バイトにし、その先頭を返す (JavaScript が、実行ファイルの道と引数を 0 で区切って書く)。
///
/// # 契約
/// - 後: 引数の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_mac か sake_run_linux か sake_run_scenes が使って空にする) @test(every_mac_program_on_node_ends_as_on_macos)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
pub extern "C" fn sake_arguments(len: usize) -> *mut u8 {
    ARGUMENTS.with(|arguments| fresh(arguments, len))
}

/// 次の [`sake_run_linux`] の標準入力の領域を `len` バイトにし、その先頭を返す (JavaScript が全てのバイトを書く)。
///
/// # 契約
/// - 後: 標準入力の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_linux が使って空にする) @test(every_linux_program_on_node_ends_as_the_reference)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
pub extern "C" fn sake_standard_input(len: usize) -> *mut u8 {
    STANDARD_INPUT.with(|bytes| fresh(bytes, len))
}

/// 領域 `region` を 0 の `len` バイトにし、その先頭を返す。
fn fresh(region: &RefCell<Vec<u8>>, len: usize) -> *mut u8 {
    let mut region = region.borrow_mut();
    region.clear();
    region.resize(len, 0);
    region.as_mut_ptr()
}

/// 領域 `region` のバイトを取り出し、空にする。
fn taken(region: &RefCell<Vec<u8>>) -> Vec<u8> {
    core::mem::take(&mut *region.borrow_mut())
}

/// 呼び出しの数を 0 に戻し、入力の領域の実行ファイルと、引数の領域を取り出す。
fn command() -> (Vec<u8>, Vec<u8>) {
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    (INPUT.with(taken), ARGUMENTS.with(taken))
}

/// 番号 `translate` の、64 ビットの翻訳の形。
fn wide_profile(translate: u32) -> Result<Option<Profile>, String> {
    match translate {
        0 => Ok(None),
        1 => Ok(Some(Profile::OPTIMIZING)),
        2 => Ok(Some(Profile { translate_after: 0, ..Profile::OPTIMIZING })),
        _ => Err(format!("error translate {translate}\n")),
    }
}

/// CPU `I` の翻訳を、V8 で `profile` の形で動かす実行器。
fn wide_translator<I: Arch>(profile: Profile) -> Result<WideJit<I, JsEngine<Addr64>>, String> {
    let engine = JsEngine::wide::<I>().map_err(|error| format!("error {error}\n"))?;
    Ok(WideJit(WideTranslator::new(engine, profile, Limits::DEFAULT)))
}

/// 64 ビットの翻訳の数と、置いているブロックの数とバイト数。
fn wide_counts<I: Arch>(jit: &WideJit<I, JsEngine<Addr64>>) -> (Stats, usize, usize) {
    (jit.0.stats(), jit.0.blocks(), jit.0.bytes())
}

/// 動かせなかったなら、誤りの報告を出力の領域へ書く。
fn settled<T>(ran: Result<T, String>) -> Option<T> {
    match ran {
        Ok(ran) => Some(ran),
        Err(error) => {
            set_output(&error);
            None
        }
    }
}

/// 終わったコマンドの報告を出力の領域へ書く。
fn report_command<E: core::fmt::Debug>(end: &E, steps: u64, stats: Option<(Stats, usize, usize)>) {
    let mut text = format!("end {end:?}\nsteps {steps}\nmemory_calls {}\nhelper_calls {}\n", MEMORY_CALLS.with(Cell::get), HELPER_CALLS.with(Cell::get));
    text.push_str(&stats_lines(stats));
    set_output(&text);
}

/// シグナルで終わったコマンドの終了コード (シェルと同じ、128 と番号の和)。
#[flux_rs::spec(fn(number: u8) -> u32[128 + number])]
fn signaled(number: u8) -> u32 {
    u32::from(number).saturating_add(128)
}

/// 入力の領域の Mac の実行ファイル (静的リンクの x86-64) を、`translate` が 1 なら製品の形の V8 の翻訳で、2 なら初めて実行する
/// ときから全てを訳す V8 の翻訳で、0 なら参照実行器で、最大 `step_limit` 個の命令まで動かす。
///
/// # 契約
/// - 後: 直前の sake_arguments の道と引数で動かし、報告を出力の領域へ書いて終了コード (シグナルなら 128 + 番号、他は u32::MAX) を返す。入力と引数の領域は空になる。`translate` が 0・1・2 でなければ誤りの報告を書いて u32::MAX @test(every_mac_program_on_node_ends_as_on_macos) @test(a_mac_loop_on_node_stays_translated)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_run_mac(translate: u32, step_limit: u64) -> u32 {
    let (exe, words) = command();
    let mut arguments: Vec<&[u8]> = Vec::new();
    for word in words.split(|byte| *byte == 0) {
        arguments.push(word);
    }
    let contents = Contents { path: arguments.first().copied().absent_default(Absent::Empty), arguments: &arguments, environment: &[] };
    let options = mac::Options { step_limit, ..mac::Options::default() };
    let mut host = JsHost::default();
    let mut input = JsInput::new(STANDARD_INPUT.with(taken));
    let mut files = match home::files() {
        Ok(files) => files,
        Err(error) => {
            set_output(&format!("error files {error:?}\n"));
            return u32::MAX;
        }
    };
    let ran = wide_profile(translate).and_then(|profile| {
        let Some(profile) = profile else { return Ok((mac::run(&mut host, &mut input, &mut Reference, &mut files, &exe, contents, options), None)) };
        let mut translator = wide_translator::<X64>(profile)?;
        let outcome = mac::run(&mut host, &mut input, &mut translator, &mut files, &exe, contents, options);
        Ok((outcome, Some(wide_counts(&translator))))
    });
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    report_command(&outcome.end, outcome.steps, stats);
    match outcome.end {
        MacEnd::Exited(code) => u32::from(code),
        MacEnd::Signaled(signal) => signaled(signal.number()),
        MacEnd::Refused(_) | MacEnd::ArgumentsTooLong | MacEnd::Unsupported(_) | MacEnd::Aborted(_) | MacEnd::Host(_) => u32::MAX,
    }
}

/// Linux のコマンドの識別。普通の利用者 (1000) の、最初のプロセスの子。
const LINUX_IDENTITY: linux::Identity = linux::Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

/// Linux の実行ファイル `exe` を、CPU `abi` の実行器で動かす。
#[flux_rs::spec(fn(u32, Abi, &[u8], &mut JsInput, linux::Contents, LinuxOptions) -> Result<(LinuxOutcome, Option<(Stats, usize, usize)>), String>)]
fn run_linux(translate: u32, abi: Abi, exe: &[u8], input: &mut JsInput, contents: linux::Contents<'_>, options: LinuxOptions) -> Result<(LinuxOutcome, Option<(Stats, usize, usize)>), String> {
    let mut host = JsHost::default();
    let host = &mut host;
    let profile = wide_profile(translate)?;
    let disk = &mut linux_home(contents.identity, host.wall(), Executable { name: contents.path, contents: exe }).map_err(|error| format!("error files {error:?}\n"))?;
    Ok(match (abi, profile) {
        (Abi::I386, None) => (sake_linux::run::run(host, input, disk, I386::new(&mut Reference), contents, options), None),
        (Abi::I386, Some(wide)) => {
            let profile = if wide.translate_after == 0 { TargetProfile::OPTIMIZED_AT_ONCE } else { TargetProfile::OPTIMIZING };
            let mut translator = sake_jit::Jit(Translator::new(JsEngine::new(), profile, Limits::DEFAULT));
            let outcome = sake_linux::run::run(host, input, disk, I386::new(&mut translator), contents, options);
            (outcome, Some((translator.stats(), translator.blocks(), translator.bytes())))
        }
        (Abi::Arm64, None) => (sake_linux::run::run(host, input, disk, Arm64::new(&mut Reference), contents, options), None),
        (Abi::Arm64, Some(profile)) => {
            let mut translator = wide_translator::<sake_ssa::arm64::Arm64>(profile)?;
            let outcome = sake_linux::run::run(host, input, disk, Arm64::new(&mut translator), contents, options);
            (outcome, Some(wide_counts(&translator)))
        }
    })
}

/// 入力の領域の Linux の実行ファイル (静的リンクの i386 か Arm64。CPU は ELF の見出しで選ぶ) を、`translate` が 1 なら製品の形の
/// V8 の翻訳で、2 なら初めて実行するときから全てを訳す V8 の翻訳で、0 なら参照実行器で、最大 `step_limit` 個の命令まで動かす。
///
/// # 契約
/// - 後: 直前の sake_arguments の道と引数、sake_standard_input の標準入力で動かし、報告を出力の領域へ書いて終了コード (シグナルなら 128 + 番号、他は u32::MAX) を返す。三つの領域は空になる。`translate` が 0・1・2 でないか、動かせる CPU の ELF でなければ誤りの報告を書いて u32::MAX @test(every_linux_program_on_node_ends_as_the_reference) @test(other_files_on_node_are_refused)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
pub extern "C" fn sake_run_linux(translate: u32, step_limit: u64) -> u32 {
    let (exe, words) = command();
    let mut input = JsInput::new(STANDARD_INPUT.with(taken));
    let mut owned = Vec::new();
    for word in words.split(|byte| *byte == 0) {
        // 0 で区切った語の中に 0 は無いので、どの語も作れる。
        owned.extend(CString::new(word));
    }
    let mut arguments = Vec::new();
    for word in &owned {
        arguments.push(word.as_c_str());
    }
    let contents = linux::Contents { path: arguments.first().copied().absent_default(Absent::Empty), arguments: &arguments, environment: &[], identity: LINUX_IDENTITY };
    let options = LinuxOptions { step_limit, ..LinuxOptions::default() };
    let ran = sake_linux::elf::machine(&exe).ok_or_else(|| "error 動かせる CPU の ELF でない\n".to_owned()).and_then(|abi| run_linux(translate, abi, &exe, &mut input, contents, options));
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    report_command(&outcome.end, outcome.steps, stats);
    match outcome.end {
        LinuxEnd::Exited(code) => u32::from(code),
        LinuxEnd::Signaled(signal) => signaled(signal.number()),
        LinuxEnd::Unsupported(_) | LinuxEnd::BadImage(_) | LinuxEnd::ArgumentsTooLong | LinuxEnd::Aborted(_) | LinuxEnd::Host(_) => u32::MAX,
    }
}
