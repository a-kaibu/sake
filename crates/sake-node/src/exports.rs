//! JavaScript から呼ぶ関数。
//!
//! 受け渡しの領域 (入力・出力・演算の引数と結果・メモリの受け渡し) はこの Wasm の記憶の中に
//! 置き、JavaScript は指し先を聞いてから読み書きする。どの領域も、JavaScript が触れるのは
//! Rust の関数を呼んでいない間か、その関数が求めた範囲だけである。

use core::cell::{Cell, RefCell};
use core::num::NonZeroU64;

use sake::end::End;
use sake::run::{CodePage, Executor, Metered, Options, Outcome, Reference, Speakers, run_with};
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
use sake_wasm::wide::dispatch::{Profile, WideTranslator};
use sake_ssa::x64::X64;

use crate::engine::{JsEngine, SCRATCH, load_word, memory, store_word, wide_compute, wide_memory};
use crate::host::{JsClock, JsHost};

/// # 契約
/// - 後: 数 `calls` を一つ増やす
/// - 変える: calls
///
/// 篩型で絞らない: 整数を受け取らず返さない (数えを足すだけ)
#[flux_rs::spec(fn(&Cell<u64>) -> ())]
fn count(calls: &Cell<u64>) {
    calls.set(calls.get().wrapping_add(1));
}

thread_local! {
    /// ブロックから sake_node.wasm への、メモリのアクセスと演算の呼び出しの数 (sake_run ごと)。
    static MEMORY_CALLS: Cell<u64> = const { Cell::new(0) };
    static HELPER_CALLS: Cell<u64> = const { Cell::new(0) };
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 次の sake_run_mac の引数 (sake_arguments が置く)。
    static ARGUMENTS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 直前の演算の結果の二語目 (受け口の `jit_high` が読む。掛け算と割り算を演算し直さない)。
    static HIGH: Cell<i64> = const { Cell::new(-1) };
    /// 直前の sake_run_profiled の記録 (sake_profile が出力の領域へ移す)。
    static PROFILE: RefCell<String> = const { RefCell::new(String::new()) };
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
#[flux_rs::spec(fn(usize, u32) -> *mut u8)]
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
#[flux_rs::spec(fn(usize) -> *mut u8)]
pub extern "C" fn sake_input(len: usize) -> *mut u8 {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.clear();
        input.resize(len, 0);
        input.as_mut_ptr()
    })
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
#[flux_rs::sig(fn(u32) -> u32)]
pub extern "C" fn sake_fold_unit(unit: u32) -> u32 {
    u16::try_from(unit).map_or(unit, |unit| u32::from(sake::host::fold_unit(unit)))
}

/// 出力の領域の先頭。
///
/// # 契約
/// - 後: 出力の領域の先頭 (次に出力を書く関数を呼ぶまで読める) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数を受け取らず返さない (決まった場所や値を返すだけ)
#[flux_rs::spec(fn() -> *const u8)]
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
#[flux_rs::spec(fn() -> usize)]
pub extern "C" fn sake_output_len() -> usize {
    OUTPUT.with(|output| output.borrow().len())
}

/// # 契約
/// - 後: 出力の領域を `text` のバイトにする
fn set_output(text: &str) {
    set_output_bytes(text.as_bytes());
}

/// # 契約
/// - 後: 出力の領域を `bytes` にする
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
#[flux_rs::spec(fn(&[u8]) -> ())]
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
#[flux_rs::spec(fn() -> usize)]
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
#[flux_rs::spec(fn() -> usize)]
pub extern "C" fn sake_jit_chain() -> usize {
    set_output_bytes(&sake_wasm::chain::module());
    sake_output_len()
}

/// 演算 `import` の口の答え: 一語目を返し、二語目を `jit_high` のために覚える。
///
/// # 契約
/// - 後: 演算 `import` の引数 `args` の答えの一語目。二語目を jit_high のために覚え、演算の呼び出しの数を一つ増やす
///
/// 篩型で絞らない: 切れ端はどの長さでも (返り値を並べるだけ)
#[flux_rs::spec(fn(Import, &[i32]) -> i64)]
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
#[flux_rs::spec(fn(i32, i32, i64, i32, i64, i32) -> i64)]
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
#[flux_rs::spec(fn() -> i64)]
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
#[flux_rs::spec(fn(u32, u32) -> i64)]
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
#[flux_rs::spec(fn(u32, u32, u32, u32) -> i32)]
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
#[flux_rs::spec(fn() -> *mut u8)]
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
#[flux_rs::spec(fn(u32, u32, u32, u32) -> i32)]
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
#[flux_rs::spec(fn(u32, u64, u32, u64) -> i32)]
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
#[flux_rs::spec(fn(u32, u64, u64, u64) -> u64)]
pub extern "C" fn sake_jit_wide_compute(code: u32, a: u64, b: u64, c: u64) -> u64 {
    HELPER_CALLS.with(count);
    wide_compute(code, a, b, c).unwrap_or_else(|| core::arch::wasm32::unreachable())
}

/// # 契約
/// - 後: 実行の結果 `outcome` と、翻訳したなら翻訳の数 `stats` を一行に一つずつ書いた報告
///
/// 篩型で絞らない: 個数はどの値でも (文に写すだけ)
#[flux_rs::spec(fn(&Outcome, Option<(Stats, usize, usize)>) -> String)]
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

/// # 契約
/// - 後: 翻訳したなら、翻訳の数 `stats` を一行に一つずつ書いたもの。翻訳していなければ空
///
/// 篩型で絞らない: 個数はどの値でも (文に写すだけ)
#[flux_rs::spec(fn(Option<(Stats, usize, usize)>) -> String)]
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
#[flux_rs::spec(fn(u32, u64, u32, u32, u32) -> u32)]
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
#[flux_rs::spec(fn(u32, u64, u32, u32, u64, u32) -> u32)]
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
#[flux_rs::spec(fn() -> usize)]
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
///
/// # 契約
/// - 後: `executor` で `exe` を `options` で実行した結果。`record` が取るなら、その枠の記録を PROFILE へ置く
/// - 変える: host
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
///
/// # 契約
/// - 後: sake_run と同じ実行・報告・終了コード。`record` が取るなら、記録を PROFILE へ置く
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
#[flux_rs::spec(fn(u32, u64, u32, u32, u32, Record) -> u32)]
fn execute(translate: u32, step_limit: u64, speakers: u32, bench: u32, code_page: u32, record: Record) -> u32 {
    let exe = INPUT.with(|input| core::mem::take(&mut *input.borrow_mut()));
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let mut host = if bench != 0 { JsHost::with_bench() } else { JsHost::default() };
    let speakers = match speakers {
        0 => Speakers::Virtual,
        1 => Speakers::None,
        _ => {
            set_output(&format!("error speakers {speakers}\n"));
            return u32::MAX;
        }
    };
    let Some(code_page) = CodePage::from_name(&code_page.to_string()) else {
        set_output(&format!("error codepage {code_page}\n"));
        return u32::MAX;
    };
    let profile = match translate {
        0 => None,
        1 => Some(TargetProfile::OPTIMIZING),
        2 => Some(TargetProfile::BASELINE),
        _ => {
            set_output(&format!("error translate {translate}\n"));
            return u32::MAX;
        }
    };
    let options = Options { step_limit, speakers, code_page, ..Options::default() };
    let (outcome, stats) = if let Some(profile) = profile {
        let mut translator = sake_jit::Jit(Translator::new(JsEngine::new(), profile, Limits::DEFAULT));
        let outcome = measured(&mut host, &mut translator, &exe, options, record);
        (outcome, Some((translator.stats(), translator.blocks(), translator.bytes())))
    } else {
        (measured(&mut host, Reference, &exe, options, record), None)
    };
    set_output(&report(&outcome, stats));
    match outcome.end {
        End::Exited { code, .. } => code,
        // ベンチは台本の終わり (`BENCH-END`) でホストが止める。それは成功。
        End::Halted if bench != 0 => 0,
        End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Broken(_) | End::Limit(_) | End::Host(_) => u32::MAX,
    }
}

/// 次の [`sake_run_mac`] の引数の領域を `len` バイトにし、その先頭を返す (JavaScript が、実行ファイルの道と引数を 0 で区切って書く)。
///
/// # 契約
/// - 後: 引数の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_mac が使って空にする) @test(every_mac_program_on_node_ends_as_on_macos)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 番号はどの値でも (JavaScript との境界を渡るだけ)
#[flux_rs::spec(fn(usize) -> *mut u8)]
pub extern "C" fn sake_arguments(len: usize) -> *mut u8 {
    ARGUMENTS.with(|arguments| {
        let mut arguments = arguments.borrow_mut();
        arguments.clear();
        arguments.resize(len, 0);
        arguments.as_mut_ptr()
    })
}

/// 入力の領域の Mac の実行ファイル (静的リンクの x86-64) を、`translate` が 1 なら製品の形の V8 の翻訳で、2 なら初めて実行する
/// ときから全てを訳す V8 の翻訳で、0 なら参照実行器で、最大 `step_limit` 個の命令まで動かす。
///
/// # 契約
/// - 後: 直前の sake_arguments の道と引数で動かし、報告を出力の領域へ書いて終了コード (シグナルなら 128 + 番号、他は u32::MAX) を返す。入力と引数の領域は空になる。`translate` が 0・1・2 でなければ誤りの報告を書いて u32::MAX @test(every_mac_program_on_node_ends_as_on_macos) @test(a_mac_loop_on_node_stays_translated)
#[unsafe(no_mangle)]
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
#[flux_rs::spec(fn(u32, u64) -> u32)]
pub extern "C" fn sake_run_mac(translate: u32, step_limit: u64) -> u32 {
    let exe = INPUT.with(|input| core::mem::take(&mut *input.borrow_mut()));
    let words = ARGUMENTS.with(|arguments| core::mem::take(&mut *arguments.borrow_mut()));
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let mut arguments: Vec<&[u8]> = Vec::new();
    for word in words.split(|byte| *byte == 0) {
        arguments.push(word);
    }
    let contents = Contents { path: arguments.first().copied().unwrap_or_default(), arguments: &arguments, environment: &[] };
    let options = mac::Options { step_limit, ..mac::Options::default() };
    let mut host = JsHost::default();
    let mut files = match home::files() {
        Ok(files) => files,
        Err(error) => {
            set_output(&format!("error files {error:?}\n"));
            return u32::MAX;
        }
    };
    let profile = match translate {
        0 => None,
        1 => Some(Profile::OPTIMIZING),
        2 => Some(Profile { translate_after: 0, ..Profile::OPTIMIZING }),
        _ => {
            set_output(&format!("error translate {translate}\n"));
            return u32::MAX;
        }
    };
    let (outcome, stats) = if let Some(profile) = profile {
        let engine = match JsEngine::wide::<X64>() {
            Ok(engine) => engine,
            Err(error) => {
                set_output(&format!("error {error}\n"));
                return u32::MAX;
            }
        };
        let mut translator = sake_jit::WideJit::<X64, _>(WideTranslator::new(engine, profile, Limits::DEFAULT));
        let outcome = mac::run(&mut host, &mut translator, &mut files, &exe, contents, options);
        (outcome, Some((translator.0.stats(), translator.0.blocks(), translator.0.bytes())))
    } else {
        (mac::run(&mut host, &mut mac::Reference, &mut files, &exe, contents, options), None)
    };
    let mut text = format!("end {:?}\nsteps {}\nmemory_calls {}\nhelper_calls {}\n", outcome.end, outcome.steps, MEMORY_CALLS.with(Cell::get), HELPER_CALLS.with(Cell::get));
    text.push_str(&stats_lines(stats));
    set_output(&text);
    match outcome.end {
        MacEnd::Exited(code) => u32::from(code),
        MacEnd::Signaled(signal) => u32::from(signal.number()).saturating_add(128),
        MacEnd::Refused(_) | MacEnd::ArgumentsTooLong | MacEnd::Unsupported(_) | MacEnd::Aborted(_) | MacEnd::Host(_) => u32::MAX,
    }
}
