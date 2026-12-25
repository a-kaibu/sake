//! `/proc/<番号>/cmdline` の内容 (Linux の `get_mm_cmdline`)。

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
        let page = area.get(..area.len().min(PAGE)).unwrap_or(area);
        // (0 があれば、それも内容に含める)
        page.iter().position(|byte| *byte == 0).map_or(page.len(), |zero| zero.saturating_add(1))
    } else {
        arguments.min(area.len())
    };
    let start = usize::try_from(at).map_or(shown, |at| at.min(shown));
    let end = usize::try_from(count).map_or(shown, |count| start.saturating_add(count).min(shown));
    area.get(start..end).unwrap_or_default()
}

#[cfg(test)]
mod tests;
