//! 子のプロセスを起こす頼みと、そのための引数の読み方 (`CreateProcessA`・`CreateProcessW`・`WinExec`)。
//!
//! 実行ファイルの名前はコマンド行の先頭の語: `"` で始まれば次の `"` まで、他は空白かタブまで。引用符の無い名前に
//! 空白があれば、Windows の文書のとおり空白の前までを短い順に試し、最後に全体を試す。最後の部分に拡張子が無ければ
//! `.exe` を足す。測っていない引数 (セキュリティの属性、作成の旗、環境、ディレクトリ、STARTUPINFO の他の欄) は扱わない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::portable::{ProcessInformationOut, ShellExecuteAt};
use sake_winapi::word::Word;

pub mod calls;
#[cfg(kani)]
mod proofs;
pub mod shell;
#[cfg(test)]
mod tests;

/// 子に渡すハンドル: CreateProcess の継承と、STARTUPINFO の標準ハンドル。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Handover {
    /// 継承の印のあるハンドルを子に継ぐか。
    pub inherit: bool,
    /// STARTF_USESTDHANDLES の標準入力・出力・エラー。
    pub streams: Option<[u32; 3]>,
}

/// `ShellExecuteEx` が子を起こせたときに呼んだ側へ残すもの (fMask の旗で決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Given {
    /// hProcess に子のハンドルを渡すか。
    pub process: bool,
    /// 最後のエラーを E_PENDING にするか。
    pub pending: bool,
}

/// 子を起こし終えたときの、親への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Answer {
    /// `CreateProcessA`: PROCESS_INFORMATION をこの番地へ書く。
    Process(ProcessInformationOut),
    /// `ShellExecuteExA`: SHELLEXECUTEINFOA (この番地) の hInstApp と hProcess を書く。
    Shell(ShellExecuteAt, Given),
    /// `ShellExecuteExW`: SHELLEXECUTEINFOW (この番地) の hInstApp と hProcess を書く。
    ShellWide(ShellExecuteAt, Given),
    /// `ShellExecuteA`: 0x2A を返し、子のハンドルは残さない。
    Instance,
    /// `ShellExecuteW`: 0x2A を返し、子のハンドルは残さない。
    InstanceWide,
    /// `WinExec`: 33 を返し、子のハンドルは残さない。
    Exec,
    /// `CreateProcessW`: PROCESS_INFORMATION をこの番地へ書く。
    WideProcess(ProcessInformationOut),
}

impl Answer {
    /// 起こすのを頼んだ関数の名前 (止めるときに使う)。
    #[must_use]
    pub const fn api(self) -> &'static str {
        match self {
            Self::Process(_) => "CreateProcessA",
            Self::Shell(..) => "ShellExecuteExA",
            Self::ShellWide(..) => "ShellExecuteExW",
            Self::Instance => "ShellExecuteA",
            Self::InstanceWide => "ShellExecuteW",
            Self::Exec => "WinExec",
            Self::WideProcess(_) => "CreateProcessW",
        }
    }
}

/// STARTUPINFO の大きさ (cb の値)。
#[must_use]
pub const fn startup_size(word: Word) -> usize {
    match word {
        Word::Narrow => 68,
        Word::Wide => 104,
    }
}

/// STARTUPINFO の dwFlags: 標準ハンドルを渡す。
const USE_STD_HANDLES: u32 = 0x100;

/// `bytes` の `at` からの 32 ビットの値。
fn word_at(bytes: &[u8], at: usize) -> Option<u32> {
    let (word, _) = bytes.get(at..)?.split_first_chunk::<4>()?;
    Some(u32::from_le_bytes(*word))
}

/// `bytes` の `at` からのハンドル。64 ビットの欄は、32 ビットの値を零か符号で広げたものだけを受ける。
fn handle_at(bytes: &[u8], at: usize, width: Word) -> Option<u32> {
    let low = word_at(bytes, at)?;
    match width {
        Word::Narrow => Some(low),
        Word::Wide => {
            let high = word_at(bytes, at.wrapping_add(4))?;
            (high == 0 || (high == u32::MAX && low >= 0x8000_0000)).then_some(low)
        }
    }
}

/// STARTUPINFO の中身 `bytes` と継承の求め `inherit` から、子に渡すハンドル。cb が構造体の大きさで、他の欄が 0 か、旗が
/// STARTF_USESTDHANDLES で標準ハンドルだけがある。欄の間の詰め物は読まない。
///
/// # 契約
/// - 拒む: 短いか cb が構造体の大きさでない、旗が STARTF_USESTDHANDLES の他、他の欄が 0 でない、旗の無い標準ハンドル、継承を偽にした旗、
///   32 ビットに収まらないハンドルは `None` @test(sake-kernel32-core launch::tests::prop_startup_information_is_read_by_width)
/// - 後: 旗があれば標準入力・出力・エラー、無ければ無し @test(sake::guests childpipe::the_default_host_matches_windows)
#[must_use]
pub fn handover_of(bytes: &[u8], width: Word, inherit: bool) -> Option<Handover> {
    // (cb の後の 0 であるべき欄の範囲, dwFlags, 標準ハンドル)
    let (zero, flags_at, streams_at): (&[(usize, usize)], usize, [usize; 3]) = match width {
        Word::Narrow => (&[(4, 44), (48, 56)], 44, [56, 60, 64]),
        Word::Wide => (&[(8, 60), (64, 68), (72, 80)], 60, [80, 88, 96]),
    };
    if bytes.len() < startup_size(width) || usize::try_from(word_at(bytes, 0)?).ok() != Some(startup_size(width)) {
        return None;
    }
    if zero.iter().any(|&(from, to)| bytes.get(from..to).is_none_or(|fields| fields.iter().any(|&byte| byte != 0))) {
        return None;
    }
    let [input, output, error] = streams_at;
    let streams = [handle_at(bytes, input, width)?, handle_at(bytes, output, width)?, handle_at(bytes, error, width)?];
    match word_at(bytes, flags_at)? {
        0 if streams == [0; 3] => Some(Handover { inherit, streams: None }),
        USE_STD_HANDLES if inherit => Some(Handover { inherit, streams: Some(streams) }),
        _ => None,
    }
}

/// コマンド行の長さの上限 (Windows の 32767 文字、0 を含まない)。
pub const MAX_COMMAND: usize = 32_767;

/// 足す拡張子。
const EXE: &[u8] = b".exe";

/// CreateProcess の、測っていない形を扱わない引数。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Extras {
    /// プロセスのセキュリティの属性の番地。
    pub process_security: u32,
    /// スレッドのセキュリティの属性の番地。
    pub thread_security: u32,
    /// 作成の旗。
    pub flags: u32,
    /// 環境の番地。
    pub environment: u32,
    /// 現在のディレクトリの番地。
    pub directory: u32,
}

/// 測った引数の形か: セキュリティの属性も旗も環境もディレクトリも無い。
///
/// # 契約
/// - 後: 五つがどれも 0 のときだけ真 @kani(child_measured_arguments)
#[must_use]
pub const fn measured_arguments(extras: Extras) -> bool {
    extras.process_security == 0 && extras.thread_security == 0 && extras.flags == 0 && extras.environment == 0 && extras.directory == 0
}

/// 空白かタブか。
fn blank<T: Copy + PartialEq + From<u8>>(unit: T) -> bool {
    unit == T::from(b' ') || unit == T::from(b'\t')
}

/// コマンド行 `command` から試す実行ファイルの名前の範囲 (先頭からの単位の数) の並び。引用符で始まれば一つ (引用符の中)、
/// 他は空白かタブの前までを短い順に、最後に先頭の語の全体。
#[must_use]
pub fn exe_names<T: Copy + PartialEq + From<u8>>(command: &[T]) -> Vec<(usize, usize)> {
    if command.first() == Some(&T::from(b'"')) {
        return quoted_end(command).map(|end| vec![(1, end)]).absent_with(Absent::NotFound, Vec::new);
    }
    let mut names = Vec::new();
    for end in 1..=command.len() {
        if name_ends_at(command, end) {
            names.push((0, end));
        }
    }
    names
}

/// `"` で始まるコマンド行 `command` の引用符の中の名前の終わり (次の `"` の位置か、無ければ終わり)。中が空なら `None`。
///
/// # 契約
/// - 拒む: 引用符の中が空なら `None` @kani(child_quoted_end)
/// - 後: 1 より大きい終わりで、1 から終わりの前までに `"` が無く、終わりは `"` の位置かコマンド行の長さ @kani(child_quoted_end)
#[must_use]
pub fn quoted_end<T: Copy + PartialEq + From<u8>>(command: &[T]) -> Option<usize> {
    let end = command.iter().skip(1).position(|&unit| unit == T::from(b'"')).map(|at| at.saturating_add(1)).absent(Absent::NotFound, command.len());
    (end > 1).then_some(end)
}

/// 引用符で始まらないコマンド行 `command` で、先頭から `end` 単位が試す名前になるか (空白かタブの並びの直前か終わりで、
/// その前の単位が空白でもタブでもない)。
///
/// # 契約
/// - 後: `0 < end <= len`、`end - 1` の単位が空白でもタブでもなく、`end` が終わりか空白かタブの位置なら真 @kani(child_name_ends_at)
#[must_use]
pub fn name_ends_at<T: Copy + PartialEq + From<u8>>(command: &[T], end: usize) -> bool {
    let Some(&last) = command.get(end.wrapping_sub(1)) else {
        return false;
    };
    !blank(last) && command.get(end).is_none_or(|&next| blank(next))
}

/// 実行ファイルの名前 `name` の最後の部分に拡張子が無ければ `.exe` を足す。
#[must_use]
pub fn with_extension(name: &[u8]) -> Vec<u8> {
    let last = name.iter().rposition(|&byte| byte == b'\\' || byte == b'/').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    let mut out = name.to_vec();
    if !name.get(last..).absent_default(Absent::PastEnd).contains(&b'.') {
        out.extend_from_slice(EXE);
    }
    out
}
