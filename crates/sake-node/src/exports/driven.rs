//! 次の実行の入力の相手と時計 (ネイティブの `sake prof run` の `--input` と `--virtual-clock`)。

use sake_trace::text;

use super::program::Refusal;
use super::unix::fresh;
use super::*;

/// 次の [`sake_run`]・[`sake_run_profiled`]・[`sake_record`](super::tracing::sake_record) の入力の台本の領域を `len` バイトにし、その先頭を返す (JavaScript が台本のファイルを書く)。
///
/// # 契約
/// - 後: 台本の領域を 0 の `len` バイトにし、その先頭を返す (次の実行が使って空にする) @test(a_script_on_the_virtual_clock_runs_on_node_as_on_the_native_host)
#[unsafe(no_mangle)]
pub extern "C" fn sake_script(len: usize) -> *mut u8 {
    SCRIPT.with(|script| fresh(script, len))
}

/// 次の [`sake_run`]・[`sake_run_profiled`]・[`sake_record`](super::tracing::sake_record) の時計を仮想の時刻にする。
///
/// # 契約
/// - 後: 次の実行だけ、時刻は 0 から、した仕事と眠りでだけ進む @test(a_script_on_the_virtual_clock_runs_on_node_as_on_the_native_host)
#[unsafe(no_mangle)]
pub extern "C" fn sake_virtual_clock() {
    VIRTUAL_CLOCK.with(|clock| clock.set(true));
}

/// 置かれた指定のホスト。`bench` が 0 でなければベンチの台本、でなく入力の台本があればその入力を返す。置かれた指定は空になる。
pub(super) fn driven(bench: u32) -> Result<JsHost, Refusal> {
    let script = SCRIPT.with(taken);
    let host = if bench != 0 {
        JsHost::with_bench()
    } else if script.is_empty() {
        JsHost::default()
    } else {
        let script = core::str::from_utf8(&script).map_err(|_| "入力の台本が UTF-8 でない".to_owned())?;
        JsHost::default().with_script(text::inputs(script).map_err(|error| format!("入力の台本を読めない: {error:?}"))?)
    };
    Ok(if VIRTUAL_CLOCK.with(Cell::take) { host.with_virtual_clock() } else { host })
}
