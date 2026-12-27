//! Mac の実行ファイル (Mach-O、x86-64) の読み込み。
//!
//! ファイルのバイト列から、`execve` が始めるときのメモリ・入口・スタックを決める純粋な計算。どのファイルを
//! どう拒むかも含めて、本物の macOS 26 が実行ファイル 488 個に出した答え (komodaru/kikizake の mac/、
//! tests/macos) と全て一致する。規則は xnu の公開ソース (`bsd/kern/mach_loader.c` など) から書き、食い違えば本物の
//! 答えを正とする。
//!
//! メモリへ実際に置くこと、引数を積むこと、動的リンカを始めることは呼ぶ側が行う。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

mod bytes;
mod commands;
mod fat;
mod linking;
mod objc;
#[cfg(kani)]
mod proofs;
mod space;

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

use crate::bytes::word;
use crate::commands::{Command, Start};
use crate::fat::Slice;
use crate::space::Space;

pub use crate::bytes::{PAGE, page_after, page_of};
pub use crate::linking::{Fixup, Import, Library, Linking, Source, Unlinkable, Value, linking};
pub use crate::objc::{Category, Class, Constant, Ivar, Method, Objc, Reference, Selector, Target, Text, Unreadable, objc};
pub use crate::space::END;

/// `execve` が始めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 実行ファイルでない (`ENOEXEC`)。
    NotExecutable,
    /// 別の CPU のプログラム (`EBADARCH`)。
    OtherProcessor,
    /// 幾つもの CPU のプログラムを持つファイルの表が壊れている (`EBADMACHO`)。
    BadTable,
    /// 前のプログラムを消した後で見つかる誤り。`execve` は戻らず、プロセスは `SIGKILL` で終わる。
    Killed(Fault),
}

/// 前のプログラムを消した後で見つかる誤りの種類。macOS はどれも `SIGKILL` にするので、種類は報告のためにある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// ロードコマンドの列がファイルか表に収まらない、または欄が足りない。
    Commands,
    /// セグメントの欄が誤っている。
    Segment,
    /// セグメントを置けない (重なる、番地の外、page zero より下)、または番地 0 の頁が閉じていない。
    Space,
    /// ファイルの先頭を持つセグメントが無い、二つある、または読んで実行できない。
    Header,
    /// 入口が無い、二つある、または読んで実行できるセグメントに無い。
    Start,
    /// ファイルの決めたスタックへ書けない。
    Stack,
    /// 動的リンカの指定が無い、二つある、または `/usr/lib/dyld` でない。
    Linker,
    /// 版の指定が二つある。
    Version,
    /// Mac で始められないプラットフォーム。
    Platform,
    /// 内容が暗号化されている。
    Encrypted,
}

/// CPU の種類 (`cputype` と `cpusubtype`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cpu {
    kind: u32,
    subtype: u32,
}

impl Cpu {
    /// この CPU (Haswell 以降の x86-64) がプログラムをどれほどよく動かすか。
    const fn grade(self) -> u32 {
        match (self.kind, self.subtype & 0x00FF_FFFF) {
            (0x0100_0007, 8) => 2,
            (0x0100_0007, 3) => 1,
            _ => 0,
        }
    }
}

/// 頁の権限。書けて読めない頁や、実行できて読めない頁は Mac の x86-64 に無い (頼んでも何もできない頁になる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rights {
    /// 何もできない。
    None,
    /// 読むだけ。
    Read,
    /// 読み書き。
    ReadWrite,
    /// 読みと実行。
    ReadExecute,
    /// 読み書きと実行。
    All,
}

/// セグメントの権限のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masks {
    /// 頼む権限。
    pub now: u32,
    /// 許す上限。
    pub most: u32,
}

impl Rights {
    /// セグメントの頼む権限と、許す上限から。ビットは 1 が読み、2 が書き、4 が実行。
    ///
    /// # 契約
    /// - 後: 両方にある権限。読みが無ければ何もできない @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn of(masks: Masks) -> Self {
        match masks.now & masks.most & 7 {
            1 => Self::Read,
            3 => Self::ReadWrite,
            5 => Self::ReadExecute,
            7 => Self::All,
            _ => Self::None,
        }
    }

    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読める権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn reads(self) -> bool {
        !matches!(self, Self::None)
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書ける権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Self::ReadWrite | Self::All)
    }

    /// 実行できるか。
    ///
    /// # 契約
    /// - 後: 実行できる権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn executes(self) -> bool {
        matches!(self, Self::ReadExecute | Self::All)
    }
}

/// 一続きの頁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region<'a> {
    /// 始まりの番地 (頁の倍数)。
    pub start: u64,
    /// バイト数 (頁の倍数で、0 でない)。
    pub size: u64,
    /// 権限。
    pub rights: Rights,
    /// 初めの内容。`size` に足りない後ろは 0。
    pub bytes: &'a [u8],
}

impl Region<'_> {
    /// 終わりの番地。
    ///
    /// # 契約
    /// - 後: 範囲のすぐ後の番地 @test(every_image_is_whole_pages_of_its_own)
    #[must_use]
    pub const fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }
}

/// `LC_UNIXTHREAD` が決める、始めるときのレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registers {
    /// RAX・RBX・RCX・RDX・RDI・RSI・RBP・RSP・R8 から R15 まで。RSP は OS が引数を置いた後の値に変わる。
    pub general: [u64; 16],
    /// RFLAGS。利用者に許さないビットは OS が落とす。
    pub flags: u64,
}

/// `LC_MAIN` の入口の呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Main {
    /// ファイルが求めるスタックの大きさ (バイト)。0 なら普通の大きさ。
    pub stack_size: u64,
}

/// 始めるときのプログラム。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image<'a> {
    /// これより下の番地には、後からも何も置けない (page zero の終わり)。
    pub lowest: u64,
    /// 重ならない範囲。ファイルの順。
    pub regions: Vec<Region<'a>>,
    /// 入口の番地。
    pub entry: u64,
    /// `LC_MAIN` の実行ファイルなら、入口は動的リンカが呼ぶ関数で、その呼び方。
    pub main: Option<Main>,
    /// ファイルが決めたスタックの上端 (下へ頁に揃える前)。`None` なら OS が場所を決める。
    pub stack: Option<u64>,
    /// 始めるときのレジスタ。
    pub registers: Registers,
    /// 入口より先に動的リンカ (`/usr/lib/dyld`) を始めるか。
    pub linker: bool,
    /// 置き場所を選ばないプログラムをずらした量。
    pub slide: u64,
    /// 動的リンカが番地を書いた後で読むだけにする範囲 (印 `SG_READ_ONLY` のセグメント) の、始まりと終わり (頁の倍数)。
    pub sealed: Option<(u64, u64)>,
}

/// `file` を実行するときのメモリを決める。`slide` は、置き場所を選ばないプログラム (PIE) をずらす量 (頁の倍数)。
///
/// # 契約
/// - 拒む: macOS が始めないファイルなら、その理由 @test(every_file_starts_as_on_macos)
/// - 後: 始めるときの範囲・入口・スタック @test(every_file_starts_as_on_macos)
pub fn load(file: &[u8], slide: u64) -> Result<Image<'_>, Refusal> {
    let slice = fat::choose(file)?;
    let head = Head::read(file, &slice)?;
    program(file, slice, &head, slide).map_err(Refusal::Killed)
}

/// Mach-O の頭 (`mach_header_64`) のうち、読み込みに使う欄。
struct Head {
    /// 頭の大きさ。
    size: u64,
    /// コマンドの数。
    count: u32,
    /// コマンドのバイト数。
    bytes: u64,
    flags: u32,
}

/// 動的リンカが要る印と、置き場所を選ばない印 (`MH_DYLDLINK`・`MH_PIE`)。
const NEEDS_LINKER: u32 = 4;
const ANYWHERE: u32 = 0x20_0000;

impl Head {
    /// 頭を読む。ファイルの終わりより後の欄は 0。
    fn read(file: &[u8], slice: &Slice) -> Result<Self, Refusal> {
        let program = usize::try_from(slice.at).ok().and_then(|at| file.get(at..)).absent_default(Absent::PastEnd);
        let field = |at: usize| word(program, at).absent(Absent::PastEnd, 0);
        let size = match field(0) {
            0xFEED_FACF => 32,
            // 32 ビットの頭は 4 バイト短い
            0xFEED_FACE => 28,
            0xCEFA_EDFE | 0xCFFA_EDFE => return Err(Refusal::OtherProcessor),
            _ => return Err(Refusal::NotExecutable),
        };
        // MH_EXECUTE
        if field(12) != 2 {
            return Err(Refusal::NotExecutable);
        }
        let cpu = Cpu { kind: field(4), subtype: field(8) };
        if cpu.grade() == 0 || slice.told.is_some_and(|told| told != cpu) {
            return Err(Refusal::OtherProcessor);
        }
        Ok(Self { size, count: field(16), bytes: u64::from(field(20)), flags: field(24) })
    }
}

/// 頭の後を読む。ここからの誤りは、前のプログラムを消した後に見つかる。
fn program<'a>(file: &'a [u8], slice: Slice, head: &Head, slide: u64) -> Result<Image<'a>, Fault> {
    let bytes = space::commands(file, &slice, head.size, head.bytes).ok_or(Fault::Commands)?;
    let commands = commands::split(bytes, head.count)?;
    let linker = links(&commands, head.flags & NEEDS_LINKER != 0)?;
    let begin = begin(&commands)?;
    if matches!(begin, Begin::Main { .. }) && !linker {
        return Err(Fault::Linker);
    }
    let registers = match begin {
        Begin::Thread(start) => start.registers,
        Begin::Main { .. } => Registers { general: [0; 16], flags: 0 },
    };
    let [_, _, _, _, _, _, _, stack, ..] = registers.general;
    let slide = if head.flags & ANYWHERE == 0 { 0 } else { slide };
    let mut space = Space::new(file, slice, slide, match begin {
        Begin::Thread(start) => start.entry.wrapping_add(slide),
        Begin::Main { .. } => u64::MAX,
    });
    for command in &commands {
        if let Command::Segment(body) = command {
            space.segment(body)?;
        }
    }
    // (`LC_MAIN` の入口は、カーネルが確かめない)
    if matches!(begin, Begin::Thread(_)) && !space.started {
        return Err(Fault::Start);
    }
    if !space.header {
        return Err(Fault::Header);
    }
    if !space::closed(space.lowest) {
        return Err(Fault::Space);
    }
    // 引数は、ファイルの決めたスタックの上端のすぐ下へ書く
    let stack = (stack != 0).then_some(stack);
    if let Some(top) = stack {
        let below = page_of(top).wrapping_sub(slide).wrapping_sub(1);
        if !space.rights(below).is_some_and(Rights::writes) {
            return Err(Fault::Stack);
        }
    }
    let (entry, main) = match begin {
        Begin::Thread(start) => (start.entry.wrapping_add(slide), None),
        Begin::Main { offset, stack_size } => (space.base.wrapping_add(offset), Some(Main { stack_size })),
    };
    Ok(Image { lowest: space.lowest, regions: space.regions, entry, main, stack, registers, linker, slide, sealed: space.sealed })
}

/// 動的リンカを使うか。版と動的リンカの指定は一つずつまで。
fn links(commands: &[Command<'_>], needed: bool) -> Result<bool, Fault> {
    let (mut version, mut linker) = (false, false);
    for command in commands {
        match command {
            Command::Version if version => return Err(Fault::Version),
            Command::Version => version = true,
            Command::Linker if linker => return Err(Fault::Linker),
            Command::Linker => linker = true,
            Command::Segment(_) | Command::Thread(_) | Command::Main(_) | Command::Other => {}
        }
    }
    if needed && !linker { Err(Fault::Linker) } else { Ok(linker) }
}

/// 始まり方。
#[derive(Clone, Copy)]
enum Begin {
    Thread(Start),
    Main { offset: u64, stack_size: u64 },
}

/// ただ一つの `LC_UNIXTHREAD` か `LC_MAIN` の始まり。
fn begin(commands: &[Command<'_>]) -> Result<Begin, Fault> {
    let mut found = None;
    for command in commands {
        let new = match command {
            Command::Thread(body) => Some(Begin::Thread(commands::start(body)?)),
            Command::Main(body) => Some(commands::main(body).map(|(offset, stack_size)| Begin::Main { offset, stack_size })?),
            Command::Segment(_) | Command::Version | Command::Linker | Command::Other => None,
        };
        if new.is_some() && std::mem::replace(&mut found, new).is_some() {
            return Err(Fault::Start);
        }
    }
    found.ok_or(Fault::Start)
}
