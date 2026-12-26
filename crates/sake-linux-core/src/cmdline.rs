//! `/proc/<番号>/cmdline` と `environ` の内容 (Linux の `get_mm_cmdline`・`environ_read`)。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

/// 引数の並びを書き換えて使うプログラム (setproctitle) の題として読む長さの上限 (一ページ)。
const PAGE: usize = 4096;

/// 位置 `at` から `count` バイトまでの内容。`area` は引数の先頭から環境の終わりまでの今のメモリ、`arguments` は引数の並びのバイト数。
///
/// 引数の並びの最後が 0 でなければ、プログラムが題に書き換えたと見て、始めから一ページのうちの最初の 0 までを内容にする。
///
/// # 契約
/// - 後: 内容の `at` からの部分で、`count` バイト以下。終わりより先は空 @test(processes_behave_like_linux) @test(sake-linux-core cmdline::tests::arguments_are_read_in_pieces)
#[must_use]
pub fn piece(area: &[u8], arguments: usize, at: u64, count: u64) -> &[u8] {
    let overwritten = arguments.checked_sub(1).and_then(|last| area.get(last)).is_some_and(|last| *last != 0);
    let shown = if overwritten {
        let page = area.get(..PAGE).absent(Absent::PastEnd, area);
        // (0 があれば、それも内容に含める)
        page.iter().position(|byte| *byte == 0).map(|zero| zero.saturating_add(1)).absent(Absent::NotFound, page.len())
    } else {
        arguments.min(area.len())
    };
    part(area.get(..shown).absent(Absent::PastEnd, area), at, count)
}

/// 環境の並びの位置 `at` から `count` バイトまで。`area` と `arguments` は [`piece`] と同じ。
///
/// # 契約
/// - 後: 引数の並びより後ろの `at` からの部分で、`count` バイト以下。終わりより先は空 @test(processes_behave_like_linux) @test(sake-linux-core cmdline::tests::the_environment_follows_the_arguments)
#[must_use]
pub fn environment(area: &[u8], arguments: usize, at: u64, count: u64) -> &[u8] {
    part(area.get(arguments..).absent_default(Absent::PastEnd), at, count)
}

/// `text` の位置 `at` から `count` バイトまで。
///
/// # 契約
/// - 後: 終わりより先は空 @test(sake-linux-core cmdline::tests::the_environment_follows_the_arguments)
#[must_use]
pub fn part(text: &[u8], at: u64, count: u64) -> &[u8] {
    let start = usize::try_from(at).map_or(text.len(), |at| at.min(text.len()));
    let end = usize::try_from(count).map_or(text.len(), |count| start.saturating_add(count).min(text.len()));
    text.get(start..end).unwrap_or_default()
}

#[cfg(test)]
mod tests;
