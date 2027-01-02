//! 実行と計測の窓口。

use super::driven::driven;
use super::program::{applied, placed, refused};
use super::*;

/// 入力の領域の実行ファイルを、`translate` が 0 でなければ翻訳したブロックを V8 で動かして、
/// 0 なら参照実行器で、最大 `step_limit` 個の命令まで実行する。`speakers` が 1 ならゲストから音の
/// 装置を無くす (0 なら仮想の装置が一つ)。`code_page` は ANSI コードページの番号 (932 か 1252)。`bench` が 0 でなければ、ゲストの標準出力の `BENCH-WAIT` の行に
/// 答えてクリックする ([`sake_drive::bench`])。報告を出力の領域へ書き、
/// 終了コードを返す (終了しなかったら u32::MAX)。
///
/// # 契約
/// - 後: 入力の領域の実行ファイルを、`translate` が 1 なら製品の形の V8 の翻訳で、2 なら baseline だけの V8 の翻訳で、0 なら参照実行器で最大 `step_limit` 個の命令まで動かし、報告を出力の領域へ書いて終了コード (終了しなかったら u32::MAX) を返す。入力の領域は空になる。`bench` が 0 でなければベンチの台本の駆動を入力の機器にし、台本の終わり (`BENCH-END`) で止めたら 0 を返す。`translate` が 0・1・2 でも `speakers` が 0・1 でも `code_page` が 932・1252 でもなければ誤りの報告を書いて u32::MAX @test(the_node_host_matches_windows_with_v8_compiled_blocks) @test(baseline_v8_blocks_match_the_reference) @test(the_input_scenario_on_node_matches_windows)
#[unsafe(no_mangle)]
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
pub extern "C" fn sake_run_profiled(translate: u32, step_limit: u64, speakers: u32, bench: u32, every: u64, code_page: u32) -> u32 {
    execute(translate, step_limit, speakers, bench, code_page, Record::On(NonZeroU64::new(every)))
}

/// 直前の [`sake_run_profiled`] の記録を出力の領域へ移し、そのバイト数を返す。
///
/// # 契約
/// - 後: 直前の sake_run_profiled の記録 (無ければ空) を出力の領域へ書き、持っていた記録を空にして、そのバイト数を返す @test(a_profiled_v8_run_matches_the_plain_run_and_writes_a_profile)
#[unsafe(no_mangle)]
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
#[flux_rs::spec(fn<X>(&mut JsHost, X, Program, Options, Record) -> Outcome)]
fn measured<X: Executor>(host: &mut JsHost, executor: X, program: Program<'_>, options: Options, record: Record) -> Outcome {
    match record {
        Record::Off => {
            let mut executor = executor;
            run_program(host, &mut executor, program, options)
        }
        Record::On(every) => metered(executor, every, |metered| run_program(host, metered, program, options)),
    }
}

/// 記録器を載せた実行器。
pub(super) type Meter<X> = Metered<X, Recorder<JsClock, NoAllocs>>;

/// `executor` に記録器 (標本の間隔は `every`。引数を記録する API は直前の [`sake_capture`] の型) を載せて `run` へ渡し、
/// 記録を [`PROFILE`] へ置く。
pub(super) fn metered<X: Executor, R>(executor: X, every: Option<NonZeroU64>, run: impl FnOnce(&mut Meter<X>) -> R) -> R {
    let (patterns, limit) = CAPTURE.with(|capture| core::mem::take(&mut *capture.borrow_mut()));
    let capture = if patterns.is_empty() { Capture::none() } else { Capture::new(&String::from_utf8_lossy(&patterns), limit) };
    let mut metered = Metered { inner: executor, meter: Recorder::new(JsClock, NoAllocs, every).with_capture(capture) };
    let ran = run(&mut metered);
    let text = metered.meter.finish().write();
    PROFILE.with(|profile| *profile.borrow_mut() = text);
    ran
}

/// [`sake_run`] と [`sake_run_profiled`] の中身。
fn execute(translate: u32, step_limit: u64, speakers: u32, bench: u32, code_page: u32, record: Record) -> u32 {
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let host = settled(driven(bench).map_err(refused));
    let Some(mut host) = host else { return u32::MAX };
    let chosen = options(step_limit, speakers, code_page).and_then(|options| Ok((options, target(translate)?)));
    let Some((options, profile)) = settled(chosen) else { return u32::MAX };
    let translator = profile.map(translator).transpose();
    let Some(translator) = settled(translator) else { return u32::MAX };
    let ran = placed(|program, given| {
        let options = match given {
            Some(given) => applied(given, program.exe, options)?,
            None => options,
        };
        let Some(mut translator) = translator else { return Ok((measured(&mut host, Reference, program, options, record), None)) };
        let outcome = super::translations::keeping(&mut translator, |translator| measured(&mut host, translator, program, options, record));
        Ok((outcome, Some(counted(&translator))))
    });
    let Some((outcome, stats)) = settled(ran.map_err(refused)) else { return u32::MAX };
    // ベンチは台本の終わり (`BENCH-END`) でホストが止める。それは成功。
    if bench != 0 && matches!(outcome.end, End::Halted) {
        set_output(&report(&outcome, stats));
        return 0;
    }
    reported(&outcome, stats)
}
