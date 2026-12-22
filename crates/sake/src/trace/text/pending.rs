//! まだ渡していない入力の書き方の読み取り。

use crate::host::Pending;
use crate::trace::ReplayError;

use super::{Event, event};

/// 時刻を決めた入力の台本を読む: 記録の `input <ナノ秒> <入力>` の行だけを並べたもの。空の行と `#` で始まる行は読まない。
///
/// # Errors
///
/// 入力の届く `input` の行でない行。
///
/// # 契約
/// - 拒む: 空でも `#` で始まるのでもない行が、入力の届く `input` の行でなければ `Format` @test(sake-host-native::bench bench::a_script_refuses_a_line_that_is_not_an_input)
/// - 後: 書いた時刻に届く入力 (同じ時刻のものは書いた順) @test(sake-host-native::bench bench::a_script_delivers_its_inputs_at_their_times)
/// - 失敗: 何も変えない @test(sake-host-native::bench bench::a_script_refuses_a_line_that_is_not_an_input)
pub fn inputs(text: &str) -> Result<Pending, ReplayError> {
    let mut pending = Pending::default();
    for (line, text) in (1..).zip(text.lines()) {
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let Event::Input { now, event: Some(event) } = event(text, line)? else {
            return Err(ReplayError::Format { line, reason: "入力の届く input の行でない" });
        };
        pending.add(now, event);
    }
    Ok(pending)
}
