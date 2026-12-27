//! `/proc/<番号>/cmdline` と `environ` の内容 (Linux の `get_mm_cmdline`・`environ_read`)。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

/// 引数の並びを書き換えて使うプログラム (setproctitle) の題として読む長さの上限 (一ページ)。
const PAGE: usize = 4096;

/// 内容のうちの読む部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 始めの位置。
    pub at: u64,
    /// バイト数の上限。
    pub count: u64,
}

/// `asked` の部分の内容。`area` は引数の先頭から環境の終わりまでの今のメモリ、`arguments` は引数の並びのバイト数。
///
/// 引数の並びの最後が 0 でなければ、プログラムが題に書き換えたと見て、始めから一ページのうちの最初の 0 までを内容にする。
///
/// # 契約
/// - 後: 内容の `asked` の部分。終わりより先は空 @test(processes_behave_like_linux) @test(sake-linux-core cmdline::tests::arguments_are_read_in_pieces)
#[must_use]
pub fn piece(area: &[u8], arguments: usize, asked: Part) -> &[u8] {
    let overwritten = arguments.checked_sub(1).and_then(|last| area.get(last)).is_some_and(|last| *last != 0);
    let shown = if overwritten {
        let page = area.get(..PAGE).absent(Absent::PastEnd, area);
        // (0 があれば、それも内容に含める)
        page.iter().position(|byte| *byte == 0).map(|zero| zero.saturating_add(1)).absent(Absent::NotFound, page.len())
    } else {
        arguments.min(area.len())
    };
    part(area.get(..shown).absent(Absent::PastEnd, area), asked)
}

/// 環境の並びの `asked` の部分。`area` と `arguments` は [`piece`] と同じ。
///
/// # 契約
/// - 後: 引数の並びより後ろの、`asked` の部分。終わりより先は空 @test(processes_behave_like_linux) @test(sake-linux-core cmdline::tests::the_environment_follows_the_arguments)
#[must_use]
pub fn environment(area: &[u8], arguments: usize, asked: Part) -> &[u8] {
    part(area.get(arguments..).absent_default(Absent::PastEnd), asked)
}

/// `text` の `asked` の部分。
///
/// # 契約
/// - 後: 終わりより先は空 @test(sake-linux-core cmdline::tests::the_environment_follows_the_arguments)
#[must_use]
pub fn part(text: &[u8], asked: Part) -> &[u8] {
    let start = usize::clamped(asked.at).min(text.len());
    let end = start.saturating_add(usize::clamped(asked.count)).min(text.len());
    text.get(start..end).absent_default(Absent::PastEnd)
}

#[cfg(test)]
mod tests;
