//! プロセスの名前と起動の情報の、ゲストに見せるバイトの形。

pub mod info;
pub mod toolhelp;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Short;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// `STARTUPINFOA`・`STARTUPINFOW` の大きさ。
const STARTUP_INFO_LEN: usize = 68;

/// モジュールのパスの文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// ANSI のバイト (GetModuleFileNameA)。
    Ansi,
    /// UTF-16 の単位 (GetModuleFileNameW)。
    Wide,
}

/// GetModuleFileNameA・W がバッファへ書くものと、その結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModulePath {
    /// バッファへ書くバイト (終わりの 0 を含む)。
    pub bytes: Vec<u8>,
    /// パスの全体が収まったときの文字数。切り詰めたときは無い。
    pub length: Option<u32>,
}

/// `size` 文字のバッファに書くパス `units`: 収まらなければ `size - 1` 文字に切り詰め、終わりの 0 を足して、ANSI は
/// 一文字 1 バイト (下の桁)、UTF-16 は 2 バイト (小さい方から) にする。
///
/// # 契約
/// - 後: `units` が `size` より短ければ全ての文字と 0、そうでなければ先頭の `size - 1` 文字と 0 を、文字の幅のバイトで並べる。`size` が 0 なら収まらず、0 の一文字だけ (呼び手は書かない) @test(module_paths_end_in_one_zero_and_keep_the_front) @kani(module_path_written)
/// - 拒む: `units` の長さが 32 ビットに収まらないか、`size` が番地の幅に収まらなければ `None`
#[must_use]
pub fn module_path(units: &[u16], width: Width, size: u32) -> Option<ModulePath> {
    let length = u32::try_from(units.len()).ok()?;
    let fits = length < size;
    let kept = if fits { units } else { units.get(..usize::try_from(size.saturating_sub(1)).ok()?).absent(Absent::PastEnd, units) };
    let units = kept.iter().copied().chain([0]);
    let bytes = match width {
        Width::Ansi => units.map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect(),
        Width::Wide => units.flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    Some(ModulePath { bytes, length: fits.then_some(length) })
}

/// UTF-16 の名前 `units` と終わりの 0 を `text` の後ろへ足し、足し始めた位置を返す。
///
/// # 契約
/// - 後: 元の列は変えず、各単位を小さいバイトから並べて 0 の単位で終える。返すのは足す前の長さ @test(wide_names_are_appended_after_what_was_there) @kani(wide_append_layout)
/// - 拒む: 位置が 32 ビットに収まらなければ `None` で何も足さない
pub fn append_wide(text: &mut Vec<u8>, units: impl IntoIterator<Item = u16>) -> Option<u32> {
    let at = u32::try_from(text.len()).ok()?;
    for unit in units {
        text.extend_from_slice(&unit.to_le_bytes());
    }
    text.extend_from_slice(&[0, 0]);
    Some(at)
}

/// 起動の情報の、呼び手ごとに違う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Startup {
    /// `lpDesktop` が指す名前。
    pub desktop: u32,
    /// `lpTitle` が指す名前。
    pub title: u32,
    /// `hStdInput`。
    pub input: u32,
    /// `hStdOutput`。
    pub output: u32,
    /// `hStdError`。
    pub error: u32,
    /// `dwFlags`。
    pub flags: u32,
    /// `wShowWindow` (後ろの cbReserved2 は 0)。
    pub show: u16,
}

/// `STARTUPINFO` の 68 バイト (A と W は名前の指し先だけが違う)。
///
/// # 契約
/// - 後: cb は 68、lpDesktop・lpTitle・dwFlags・wShowWindow と末尾の 3 語は `startup` の値、他は 0 @test(startup_records_place_each_field) @kani(startup_record_layout)
#[must_use]
pub fn startup_record(startup: Startup) -> [u8; STARTUP_INFO_LEN] {
    let Startup { desktop, title, input, output, error, flags, show } = startup;
    let mut words = [0u32; 17];
    let [cb, _, desktop_at, title_at, _, _, _, _, _, _, _, flags_at, show_at, _, input_at, output_at, error_at] = &mut words;
    *cb = 68;
    *desktop_at = desktop;
    *title_at = title;
    *flags_at = flags;
    *show_at = u32::from(show);
    *input_at = input;
    *output_at = output;
    *error_at = error;
    let mut bytes = [0; STARTUP_INFO_LEN];
    for (chunk, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// 64 ビットの STARTUPINFO の、欄を置いた 8 バイトごとの語。ハンドルは符号を広げる。
///
/// # 契約
/// - 後: cb (104) は語 0、lpDesktop は語 2、lpTitle は語 3、dwFlags は語 7 の上、wShowWindow は語 8 の下、標準のハンドルは語 10 から 12。
///   他は 0 @test(startup_records_place_each_field)
#[must_use]
pub fn wide_startup_record(startup: Startup) -> [u64; 13] {
    let Startup { desktop, title, input, output, error, flags, show } = startup;
    let handle = |value: u32| i64::from(value.cast_signed()).cast_unsigned();
    let [f0, f1, f2, f3] = flags.to_le_bytes();
    let flags = u64::from_le_bytes([0, 0, 0, 0, f0, f1, f2, f3]);
    [104, 0, u64::from(desktop), u64::from(title), 0, 0, 0, flags, u64::from(show), 0, handle(input), handle(output), handle(error)]
}
