//! ELF の実行ファイルの解析: バイト列から、置く前のイメージ。
//!
//! 受け付けるのは i386 と Arm64 の実行ファイル (ET_EXEC と ET_DYN) と、PT_INTERP の指す動的リンカ。ページの内容は
//! Linux と同じに作る: 区画は、ファイルのページをそのまま写して置く。区画の先頭より前と、ファイルの部分の終わりより後の
//! バイトも同じページのファイルの内容が見え、メモリの部分がファイルの部分より長いときだけ、その続きをページの終わりまで
//! 0 にして、残りのページを 0 で足す。

use sake_linux_core::stat::Span;
use kome::{Access, AddrWidth, Prot};
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::space::{page_down, page_up};

use crate::abi::Abi;

#[cfg(test)]
mod tests;

/// 扱わない形の実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// x86-64 の実行ファイル。
    X64,
    /// ファイルの終わりより後のページを見せる区画 (Linux では触れると SIGBUS)。
    PastEndOfFile,
}

/// 壊れている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Malformed {
    /// ELF ではない。
    Magic,
    /// 動かす CPU の実行ファイルではない。
    Machine,
    /// プログラムヘッダの表が無いか、大きさが正しくないか、ファイルの外へ出る。
    ProgramHeaders,
    /// 区画の番地・位置・長さが正しくない。
    Segment,
    /// 区画どうしか、区画とスタックが同じページに重なる。
    Overlap,
    /// PT_INTERP の名前が正しくないか、指す動的リンカが開けないか ELF でない。
    Interpreter,
}

/// 読めない実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElfError {
    /// 扱わない形。
    Unsupported(Feature),
    /// 壊れている。
    Malformed(Malformed),
}

impl From<Malformed> for ElfError {
    fn from(error: Malformed) -> ElfError {
        ElfError::Malformed(error)
    }
}

/// 置く区画。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 先頭の番地 (ページの境)。
    pub start: u64,
    /// 内容 (ページの倍数で、一ページ以上)。
    pub contents: Vec<u8>,
    /// 内容の後に続く、0 のページのバイト数 (ページの倍数)。
    pub zeroes: u64,
    /// 権限。
    pub prot: Prot,
}

/// スタックの印 (PT_GNU_STACK)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackMark {
    /// 印が無い。i386 の Linux は古い実行ファイルとして、読める全てのページを実行できるようにする。
    Absent,
    /// 実行できるスタックを求める。
    Executable,
    /// 実行できないスタックを求める。
    Data,
}

/// 番地の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addressing {
    /// 番地が決まっている (ET_EXEC)。
    Fixed,
    /// 番地は置く側が決める (ET_DYN)。区画の番地は、置く所からの差。
    Relative,
}

/// 置く前のイメージ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// 番地の決め方。
    pub addressing: Addressing,
    /// 区画の揃え (PT_LOAD の p_align のうち 2 の冪の最も大きいものを、ページへ切り上げたもの)。
    pub align: u64,
    /// PT_INTERP の指す動的リンカの名前。
    pub interpreter: Option<Vec<u8>>,
    /// 入口の番地。
    pub entry: u64,
    /// メモリの中のプログラムヘッダの番地 (どの区画にも入っていなければ 0)。
    pub headers: u64,
    /// プログラムヘッダの数。
    pub header_count: u16,
    /// 区画 (番地の昇順で、重ならない)。
    pub segments: Vec<Segment>,
    /// 最も後ろの区画の、メモリの部分の終わり (揃えていない)。
    pub end: u64,
    /// スタックの印。
    pub stack: StackMark,
    /// 実行できる区画の内容の、最も低い先頭と最も高い終わり。
    pub code: Span,
    /// 最も高い区画の先頭と、内容の最も高い終わり。
    pub data: Span,
}

/// 識別 (e_ident) の長さと、その後の種類・CPU の欄までの長さ。
const IDENTITY: usize = 20;
/// 識別: 32 ビット (EI_CLASS)。
const CLASS_32: u8 = 1;
/// 識別: 64 ビット (EI_CLASS)。
const CLASS_64: u8 = 2;
/// 識別: リトルエンディアン (EI_DATA)。
const DATA_LITTLE: u8 = 1;
/// 種類: 番地の決まった実行ファイル。
const ET_EXEC: u16 = 2;
/// 種類: 番地の決まっていない実行ファイル。
const ET_DYN: u16 = 3;
/// CPU: i386。
const EM_386: u16 = 3;
/// CPU: Arm64。
const EM_AARCH64: u16 = 183;
/// CPU: x86-64。
const EM_X86_64: u16 = 62;
/// プログラムヘッダの表のバイト数の上限 (load_elf_phdrs)。
const TABLE_LIMIT: usize = 65536;
/// PT_INTERP の名前の長さの上限 (PATH_MAX)。
const PATH_MAX: u64 = 4096;
/// 区画の種類: メモリに置く。
const PT_LOAD: u32 = 1;
/// 区画の種類: 動的リンカの名前。
const PT_INTERP: u32 = 3;
/// 区画の種類: スタックの印。
const PT_GNU_STACK: u32 = 0x6474_E551;
/// 権限: 実行。
const PF_X: u32 = 1;
/// 権限: 書き。
const PF_W: u32 = 2;
/// 権限: 読み。
const PF_R: u32 = 4;

/// `bytes` の `at` から 16 ビット。
fn half(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_le_bytes)
}

/// `bytes` の `at` から 32 ビット。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

/// `bytes` の `at` から、幅 `width` の番地か長さ。
///
/// # 契約
/// - 拒む: `bytes` の外へ出れば `None`
/// - 後: `at` からの 32 ビットか 64 ビット (リトルエンディアン) @test(sake-linux elf::tests::a_segment_shows_whole_file_pages)
///
/// 篩型で絞らない: 位置はどの値でも (外なら None)
fn wide(bytes: &[u8], at: usize, width: AddrWidth) -> Option<u64> {
    match width {
        AddrWidth::Bits32 => word(bytes, at).map(u64::from),
        AddrWidth::Bits64 => bytes.get(at..at.checked_add(8)?)?.try_into().ok().map(u64::from_le_bytes),
    }
}

/// プログラムヘッダ一つの長さ。
///
/// # 契約
/// - 後: Elf32_Phdr は 32、Elf64_Phdr は 56 @test(sake-linux elf::tests::segments_above_4_gib_keep_their_address)
#[must_use]
#[flux_rs::spec(fn(AddrWidth) -> u16{v: v <= 56})]
pub const fn program_header_len(width: AddrWidth) -> u16 {
    match width {
        AddrWidth::Bits32 => 32,
        AddrWidth::Bits64 => 56,
    }
}

/// ELF ヘッダの、識別の後ろの欄。
struct Header {
    entry: u64,
    /// プログラムヘッダの表の、ファイルの中の位置。
    table: u64,
    /// プログラムヘッダ一つの長さ。
    size: u16,
    /// プログラムヘッダの数。
    count: u16,
}

/// `exe` の ELF ヘッダ。
///
/// # 契約
/// - 拒む: `exe` がヘッダより短ければ `None`
/// - 後: 入口、プログラムヘッダの表の位置・一つの長さ・数 @test(sake-linux elf::tests::other_files_are_refused_with_their_reason)
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りるかを確かめる)
fn header(exe: &[u8], width: AddrWidth) -> Option<Header> {
    let (table, size, count, len) = match width {
        AddrWidth::Bits32 => (28, 42, 44, 52),
        AddrWidth::Bits64 => (32, 54, 56, 64),
    };
    let head = exe.get(..len)?;
    Some(Header { entry: wide(head, 24, width)?, table: wide(head, table, width)?, size: half(head, size)?, count: half(head, count)? })
}

/// プログラムヘッダ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProgramHeader {
    kind: u32,
    offset: u64,
    address: u64,
    file_len: u64,
    memory_len: u64,
    flags: u32,
    align: u64,
}

/// `bytes` の `at` にあるプログラムヘッダ。
fn program_header(bytes: &[u8], at: usize, width: AddrWidth) -> Option<ProgramHeader> {
    let (offset, address, file_len, memory_len, flags, align) = match width {
        AddrWidth::Bits32 => (4, 8, 16, 20, 24, 28),
        AddrWidth::Bits64 => (8, 16, 32, 40, 4, 48),
    };
    let field = |index: usize| wide(bytes, at.checked_add(index)?, width);
    Some(ProgramHeader { kind: word(bytes, at)?, offset: field(offset)?, address: field(address)?, file_len: field(file_len)?, memory_len: field(memory_len)?, flags: word(bytes, at.checked_add(flags)?)?, align: field(align)? })
}

/// 区画の旗の権限。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限。どちらの CPU のページも、書けるか実行できれば読める @test(sake-linux elf::tests::protections_follow_the_flags)
///
/// 篩型で絞らない: 旗はどのビットの組でも (知らないビットは見ない)
const fn protection(flags: u32) -> Prot {
    let (read, write, execute) = (flags & PF_R != 0, flags & PF_W != 0, flags & PF_X != 0);
    Prot::NONE.with_if(Access::Read, read || write || execute).with_if(Access::Write, write).with_if(Access::Execute, execute)
}

/// 区画 `header` を、ファイル `exe` から作る。`limit` は番地の上限 (含まない)。
///
/// # 契約
/// - 拒む: ファイルの部分がメモリの部分より長い、番地と位置のページの中の位置が違う、番地の上限を超えるなら `Malformed::Segment`。ファイルの終わりより後のページを見せるなら `Feature::PastEndOfFile`
/// - 後: ファイルのページをそのまま写した内容と、その後の 0 のページ @test(sake-linux elf::tests::a_segment_shows_whole_file_pages) @test(sake-linux elf::tests::the_rest_of_the_last_page_is_zero_only_past_the_file_part)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn segment(exe: &[u8], header: ProgramHeader, limit: u64) -> Result<Segment, ElfError> {
    let ProgramHeader { offset, address, file_len, memory_len, .. } = header;
    let start = page_down(address);
    let lead = address.wrapping_sub(start);
    // 番地の上限はページの境なので、切り上げる前に比べても同じ。
    let end = address.checked_add(memory_len).filter(|end| *end <= limit).ok_or(Malformed::Segment)?;
    let memory_end = page_up(end);
    if file_len > memory_len || (file_len > 0 && offset.wrapping_sub(page_down(offset)) != lead) {
        return Err(Malformed::Segment.into());
    }
    let prot = protection(header.flags);
    if file_len == 0 {
        return Ok(Segment { start, contents: Vec::new(), zeroes: memory_end.saturating_sub(start), prot });
    }
    // ファイルの部分の、内容の中での終わり。
    let part_end = lead.saturating_add(file_len);
    let shown = page_up(part_end);
    let file_start = page_down(offset);
    if file_start.saturating_add(page_down(shown.wrapping_sub(1))) >= len64(exe.len()) {
        return Err(ElfError::Unsupported(Feature::PastEndOfFile));
    }
    let size = |value: u64| usize::try_from(value).map_err(|_| ElfError::Malformed(Malformed::Segment));
    let shown_len = size(shown)?;
    let mut contents: Vec<u8> = exe.iter().copied().skip(size(file_start)?).take(shown_len).collect();
    contents.resize(shown_len, 0);
    if memory_len > file_len
        && let Some(rest) = contents.get_mut(size(part_end)?..)
    {
        rest.fill(0);
    }
    Ok(Segment { start, contents, zeroes: memory_end.saturating_sub(start.saturating_add(shown)), prot })
}

/// `abi` の、ELF のクラスと CPU の番号。
///
/// # 契約
/// - 後: i386 は 32 ビットの 3、Arm64 は 64 ビットの 183 @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
#[flux_rs::spec(fn(Abi) -> (u8{v: v == 1 || v == 2}, u16{v: v == 3 || v == 183}))]
const fn identity(abi: Abi) -> (u8, u16) {
    match abi {
        Abi::I386 => (CLASS_32, EM_386),
        Abi::Arm64 => (CLASS_64, EM_AARCH64),
    }
}

/// 実行ファイル `exe` の種類。
///
/// # 契約
/// - 拒む: ELF でないか、動かせる CPU のものでなければ `None` @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
/// - 後: ヘッダの名乗る種類 @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけ読む)
#[must_use]
pub fn machine(exe: &[u8]) -> Option<Abi> {
    if exe.get(..4) != Some(b"\x7FELF") || exe.get(5) != Some(&DATA_LITTLE) {
        return None;
    }
    [Abi::I386, Abi::Arm64].into_iter().find(|abi| {
        let (class, number) = identity(*abi);
        exe.get(4) == Some(&class) && half(exe, 18) == Some(number)
    })
}

/// 動かすプログラム: 実行ファイルと、PT_INTERP の指す動的リンカ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// 実行ファイル。
    pub main: Image,
    /// 動的リンカ (実行ファイルに PT_INTERP が無ければ無い)。
    pub interpreter: Option<Image>,
}

/// PT_INTERP `header` の指す名前 (最初の 0 の前まで)。
///
/// # 契約
/// - 拒む: 長さが 2 未満か PATH_MAX を超える、ファイルの外へ出る、最後が 0 でないなら `Malformed::Interpreter`
/// - 後: 名前 @test(sake-linux elf::tests::the_interpreter_is_named)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn interpreter(exe: &[u8], header: ProgramHeader) -> Result<Vec<u8>, Malformed> {
    if !(2..=PATH_MAX).contains(&header.file_len) {
        return Err(Malformed::Interpreter);
    }
    let from = usize::try_from(header.offset).map_err(|_| Malformed::Interpreter)?;
    let len = usize::try_from(header.file_len).map_err(|_| Malformed::Interpreter)?;
    let text = exe.get(from..from.checked_add(len).ok_or(Malformed::Interpreter)?).ok_or(Malformed::Interpreter)?;
    if text.last() != Some(&0) {
        return Err(Malformed::Interpreter);
    }
    Ok(text.iter().copied().take_while(|byte| *byte != 0).collect())
}

impl Image {
    /// 全ての番地を `bias` だけ後ろへずらしたもの。
    ///
    /// # 契約
    /// - 拒む: 区画が `abi` の利用者の番地の終わりを超えるなら `None`
    /// - 後: 入口、プログラムヘッダ、区画、終わり、命令とデータの所の番地が `bias` だけ増える。番地は決まったもの (`Fixed`) になる @test(sake-linux elf::tests::a_moved_image_keeps_its_shape)
    ///
    /// 篩型で絞らない: 番地はどの値でも (超えれば断る)
    #[must_use]
    pub(crate) fn moved(mut self, bias: u64, abi: Abi) -> Option<Image> {
        let limit = abi.task_end();
        for segment in &mut self.segments {
            segment.start = segment.start.checked_add(bias)?;
            segment.start.checked_add(len64(segment.contents.len()))?.checked_add(segment.zeroes).filter(|end| *end <= limit)?;
        }
        let along = |span: Span| Span { start: span.start.saturating_add(bias), end: span.end.saturating_add(bias) };
        self.entry = self.entry.wrapping_add(bias);
        self.headers = self.headers.wrapping_add(bias);
        self.end = self.end.saturating_add(bias);
        self.code = along(self.code);
        self.data = along(self.data);
        self.addressing = Addressing::Fixed;
        Some(self)
    }

    /// 最初の区画の先頭と、最後の区画の終わり。
    ///
    /// # 契約
    /// - 後: 区画が無ければ両方 0 @test(sake-linux elf::tests::a_moved_image_keeps_its_shape)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub(crate) fn extent(&self) -> Span {
        let start = self.segments.first().map(|segment| segment.start).absent(Absent::Empty, 0);
        let end = self.segments.last().map(|segment| segment.start.saturating_add(len64(segment.contents.len())).saturating_add(segment.zeroes)).absent(Absent::Empty, 0);
        Span { start, end }
    }
}

/// `abi` の実行ファイル `exe` を読む。区画は、利用者の番地の終わりより前に置けるものだけを受け付ける。
///
/// # 契約
/// - 拒む: ELF でない・`abi` の CPU でない・表や区画や PT_INTERP が正しくないなら `Malformed`、x86-64 とファイルの後ろを見せる区画なら `Unsupported` @test(sake-linux elf::tests::other_files_are_refused_with_their_reason) @test(sake-linux elf::tests::any_bytes_parse_without_panicking)
/// - 後: 番地の決め方、入口、メモリの中のプログラムヘッダ、番地の昇順で重ならない区画、メモリの部分の終わり、スタックの印、動的リンカの名前 @test(sake-linux elf::tests::a_segment_shows_whole_file_pages)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn parse(exe: &[u8], abi: Abi) -> Result<Image, ElfError> {
    let head = exe.get(..IDENTITY).ok_or(Malformed::Magic)?;
    if head.get(..4) != Some(b"\x7FELF") {
        return Err(Malformed::Magic.into());
    }
    let kind = half(head, 16);
    // (i386 の Linux のプロセスは、カーネルが 64 ビットなら x86-64 の実行ファイルも始められる)
    if abi == Abi::I386 && half(head, 18) == Some(EM_X86_64) {
        return Err(ElfError::Unsupported(Feature::X64));
    }
    // (カーネルは、クラスと並びの欄を見ない)
    if half(head, 18) != Some(identity(abi).1) || (kind != Some(ET_EXEC) && kind != Some(ET_DYN)) {
        return Err(Malformed::Machine.into());
    }
    let width = abi.width();
    let Header { entry, table, size, count } = header(exe, width).ok_or(Malformed::Magic)?;
    if size != program_header_len(width) || count == 0 || usize::from(count).saturating_mul(usize::from(size)) > TABLE_LIMIT {
        return Err(Malformed::ProgramHeaders.into());
    }
    let first = usize::try_from(table).map_err(|_| Malformed::ProgramHeaders)?;
    let mut headers = Vec::with_capacity(usize::from(count));
    for index in 0..count {
        let at = first.checked_add(usize::from(index).saturating_mul(usize::from(size))).ok_or(Malformed::ProgramHeaders)?;
        headers.push(program_header(exe, at, width).ok_or(Malformed::ProgramHeaders)?);
    }
    // (最初の PT_INTERP だけを見る)
    let interpreter = headers.iter().find(|header| header.kind == PT_INTERP).map(|header| interpreter(exe, *header)).transpose()?;
    let addressing = if kind == Some(ET_DYN) { Addressing::Relative } else { Addressing::Fixed };
    let mut image = Image { addressing, align: 0, interpreter, entry, headers: 0, header_count: count, segments: Vec::new(), end: 0, stack: StackMark::Absent, code: Span { start: u64::MAX, end: 0 }, data: Span::default() };
    for header in headers {
        // (Linux の load_elf_binary と同じ数え方)
        if header.kind == PT_LOAD {
            let file_end = header.address.saturating_add(header.file_len);
            if header.flags & PF_X != 0 {
                image.code = Span { start: image.code.start.min(header.address), end: image.code.end.max(file_end) };
            }
            image.data = Span { start: image.data.start.max(header.address), end: image.data.end.max(file_end) };
            if header.align.is_power_of_two() {
                image.align = page_up(header.align.max(image.align));
            }
        }
        if header.kind == PT_GNU_STACK {
            image.stack = if header.flags & PF_X == 0 { StackMark::Data } else { StackMark::Executable };
        }
        if header.kind != PT_LOAD || (header.memory_len == 0 && header.file_len == 0) {
            continue;
        }
        image.segments.push(segment(exe, header, abi.task_end())?);
        // 番地の上限の中なので溢れない。
        image.end = image.end.max(header.address.saturating_add(header.memory_len));
        if let Some(into) = table.checked_sub(header.offset).filter(|into| *into < header.file_len) {
            image.headers = header.address.saturating_add(into);
        }
    }
    image.segments.sort_by_key(|segment| segment.start);
    let mut free = 0u64;
    for segment in &image.segments {
        if segment.start < free {
            return Err(Malformed::Overlap.into());
        }
        free = segment.start.saturating_add(len64(segment.contents.len())).saturating_add(segment.zeroes);
    }
    if image.segments.is_empty() {
        return Err(Malformed::Segment.into());
    }
    Ok(image)
}
