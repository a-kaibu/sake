//! ロードコマンドの列: 区切り方と、メモリを作らないコマンドの決まり。

use crate::{Fault, Registers};
use crate::bytes::{long, word};

/// `x86_THREAD_STATE64` の番号と、32 ビットで数えた大きさ。
const STATE: u32 = 4;
const STATE_WORDS: u32 = 42;
/// 種類と大きさを含む、状態一つのバイト数。
const STATE_BYTES: usize = 8 + 42 * 4;

/// カーネルがこの道では始めないプラットフォーム (iOS と DriverKit)。
const IOS: u32 = 2;
const DRIVER_KIT: u32 = 10;

/// 一つのロードコマンド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command<'a> {
    /// `LC_SEGMENT_64` の、番号と大きさの後のバイト列。
    Segment(&'a [u8]),
    /// `LC_UNIXTHREAD` の同じもの。
    Thread(&'a [u8]),
    /// `LC_VERSION_MIN_*` と `LC_BUILD_VERSION`。
    Version,
    /// `LC_LOAD_DYLINKER` (`/usr/lib/dyld`)。
    Linker,
    /// カーネルが読まないコマンド。
    Other,
}

/// 最初のスレッドの始まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Start {
    /// 入口の番地 (0 もありうる)。
    pub entry: u64,
    /// 入口とスタックの他も含めた、始めるときのレジスタ。
    pub registers: Registers,
}

/// 一つのコマンドを読む。`body` は番号と大きさの後のバイト列。
///
/// # 契約
/// - 拒む: 欄が足りない、32 ビットのセグメント、始められないプラットフォーム、暗号化された内容、`/usr/lib/dyld` 以外の動的リンカ、`LC_MAIN` なら `Fault`
/// - 後: コマンドの種類
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (知らない番号は Other)
#[flux_rs::spec(fn(u32, &[u8]) -> Result<Command, Fault>)]
fn command(id: u32, body: &[u8]) -> Result<Command<'_>, Fault> {
    let has = |count: usize| if body.len() < count { Err(Fault::Commands) } else { Ok(()) };
    match id {
        0x19 => Ok(Command::Segment(body)),
        0x5 => Ok(Command::Thread(body)),
        // LC_SEGMENT
        0x1 => Err(Fault::Segment),
        // LC_UUID
        0x1B => has(16).map(|()| Command::Other),
        // LC_VERSION_MIN_MACOSX・IPHONEOS・TVOS・WATCHOS
        0x24 | 0x25 | 0x2F | 0x30 => has(8).map(|()| Command::Version),
        // LC_BUILD_VERSION
        0x32 => {
            has(16)?;
            if matches!(word(body, 0), Some(IOS | DRIVER_KIT)) { Err(Fault::Platform) } else { Ok(Command::Version) }
        }
        // LC_ENCRYPTION_INFO・LC_ENCRYPTION_INFO_64: 復号する鍵は無い
        0x21 | 0x2C => match word(body, 8) {
            Some(0) => Ok(Command::Other),
            Some(_) => Err(Fault::Encrypted),
            None => Err(Fault::Commands),
        },
        0xE => if linker(body) { Ok(Command::Linker) } else { Err(Fault::Linker) },
        // LC_MAIN: 入口は動的リンカだけが読み、LC_UNIXTHREAD とは両立しない
        0x8000_0028 => Err(Fault::Start),
        _ => Ok(Command::Other),
    }
}

/// `LC_LOAD_DYLINKER` の名前が、ただ一つある動的リンカか。名前の位置はコマンドの先頭から数える。
///
/// # 契約
/// - 後: 名前が 0 で終わる `/usr/lib/dyld` なら真
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn linker(body: &[u8]) -> bool {
    let name = word(body, 0).and_then(|at| usize::try_from(at).ok()).and_then(|at| body.get(at.checked_sub(8)?..));
    name.is_some_and(|name| name.starts_with(b"/usr/lib/dyld\0"))
}

/// コマンドの列を区切って読む。
///
/// # 契約
/// - 拒む: `count` 個のコマンドが `bytes` に収まらない、またはどれかが拒まれれば `Fault`
/// - 後: 先頭から `count` 個のコマンド。後ろの余りは読まない @test(every_file_starts_as_on_macos)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 数はどの値でも (収まらなければ Fault)
#[flux_rs::spec(fn(&[u8], u32) -> Result<Vec<Command>, Fault>)]
pub(crate) fn split(bytes: &[u8], count: u32) -> Result<Vec<Command<'_>>, Fault> {
    let mut rest = bytes;
    let mut all = Vec::new();
    for _ in 0..count {
        let id = word(rest, 0).ok_or(Fault::Commands)?;
        let size = word(rest, 4).and_then(|size| usize::try_from(size).ok()).ok_or(Fault::Commands)?;
        all.push(command(id, rest.get(8..size).ok_or(Fault::Commands)?)?);
        rest = rest.get(size..).ok_or(Fault::Commands)?;
    }
    Ok(all)
}

/// `LC_UNIXTHREAD` の中の状態を順に読む。
///
/// # 契約
/// - 拒む: 状態が無い、途中で終わる、または `x86_THREAD_STATE64` でないものがあれば `Fault::Start`
/// - 後: 最後の状態の入口とレジスタ @test(every_file_starts_as_on_macos)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[u8]) -> Result<Start, Fault>)]
pub(crate) fn start(body: &[u8]) -> Result<Start, Fault> {
    let mut rest = body;
    let mut last = None;
    while !rest.is_empty() {
        if (word(rest, 0), word(rest, 4)) != (Some(STATE), Some(STATE_WORDS)) {
            return Err(Fault::Start);
        }
        let state = rest.get(..STATE_BYTES).ok_or(Fault::Start)?;
        last = Some(state);
        rest = rest.get(STATE_BYTES..).ok_or(Fault::Start)?;
    }
    last.and_then(registers).ok_or(Fault::Start)
}

/// `x86_THREAD_STATE64` 一つの入口とレジスタ。欄は rax rbx rcx rdx rdi rsi rbp rsp r8 … r15 rip rflags cs fs gs の順。
///
/// # 契約
/// - 拒む: `state` が短ければ `None`
/// - 後: 欄の値
#[flux_rs::spec(fn(&[u8]) -> Option<Start>)]
fn registers(state: &[u8]) -> Option<Start> {
    let at = |index: usize| long(state, index.saturating_mul(8).saturating_add(8));
    let general = [at(0)?, at(1)?, at(2)?, at(3)?, at(4)?, at(5)?, at(6)?, at(7)?, at(8)?, at(9)?, at(10)?, at(11)?, at(12)?, at(13)?, at(14)?, at(15)?];
    Some(Start { entry: at(16)?, registers: Registers { general, flags: at(17)? } })
}
