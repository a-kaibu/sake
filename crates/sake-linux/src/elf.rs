//! ELF の実行ファイルの解析: バイト列から、置く前のイメージ。
//!
//! 受け付けるのは i386 の、番地の決まった静的リンクの実行ファイル (ET_EXEC、PT_INTERP 無し)。ページの内容は
//! Linux と同じに作る: 区画は、ファイルのページをそのまま写して置く。区画の先頭より前と、ファイルの部分の終わりより後の
//! バイトも同じページのファイルの内容が見え、メモリの部分がファイルの部分より長いときだけ、その続きをページの終わりまで
//! 0 にして、残りのページを 0 で足す。

use kome::{Access, Prot};
use sake::guest::{Va, host_len, len64};
use sake_process::space::{page_down, page_up};

#[cfg(test)]
mod tests;

/// 扱わない形の実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// 番地の決まっていない実行ファイル (ET_DYN)。
    PositionIndependent,
    /// 動的リンク (PT_INTERP)。
    Interpreter,
    /// ファイルの終わりより後のページを見せる区画 (Linux では触れると SIGBUS)。
    PastEndOfFile,
}

/// 壊れている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Malformed {
    /// ELF ではない。
    Magic,
    /// i386 の 32 ビットの実行ファイルではない。
    Machine,
    /// プログラムヘッダの表が無いか、大きさが正しくないか、ファイルの外へ出る。
    ProgramHeaders,
    /// 区画の番地・位置・長さが正しくない。
    Segment,
    /// 区画どうしか、区画とスタックが同じページに重なる。
    Overlap,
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
    pub start: Va,
    /// 内容 (ページの倍数で、一ページ以上)。
    pub contents: Vec<u8>,
    /// 内容の後に続く、0 のページのバイト数 (ページの倍数)。
    pub zeroes: u32,
    /// 権限。
    pub prot: Prot,
}

/// スタックの印 (PT_GNU_STACK)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackMark {
    /// 印が無い。Linux は i386 の古い実行ファイルとして、読める全てのページを実行できるようにする。
    Absent,
    /// 実行できるスタックを求める。
    Executable,
    /// 実行できないスタックを求める。
    Data,
}

/// 置く前のイメージ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// 入口の番地。
    pub entry: Va,
    /// メモリの中のプログラムヘッダの番地 (どの区画にも入っていなければ 0)。
    pub headers: Va,
    /// プログラムヘッダの数。
    pub header_count: u16,
    /// 区画 (番地の昇順で、重ならない)。
    pub segments: Vec<Segment>,
    /// 最も後ろの区画の、メモリの部分の終わり (揃えていない)。
    pub end: Va,
    /// スタックの印。
    pub stack: StackMark,
}

/// ELF ヘッダの長さ。
const HEADER: usize = 52;
/// プログラムヘッダ一つの長さ。
pub const PROGRAM_HEADER: u16 = 32;
/// 識別: 32 ビット (EI_CLASS)。
const CLASS_32: u8 = 1;
/// 識別: リトルエンディアン (EI_DATA)。
const DATA_LITTLE: u8 = 1;
/// 種類: 番地の決まった実行ファイル。
const ET_EXEC: u16 = 2;
/// 種類: 番地の決まっていない実行ファイル。
const ET_DYN: u16 = 3;
/// CPU: i386。
const EM_386: u16 = 3;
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
///
/// # 契約
/// - 拒む: `bytes` の外へ出れば `None`
/// - 後: `at` からの 16 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (外なら None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u16>)]
fn half(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_le_bytes)
}

/// `bytes` の `at` から 32 ビット。
///
/// # 契約
/// - 拒む: `bytes` の外へ出れば `None`
/// - 後: `at` からの 32 ビット (リトルエンディアン)
///
/// 篩型で絞らない: 位置はどの値でも (外なら None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

/// プログラムヘッダ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProgramHeader {
    kind: u32,
    offset: u32,
    address: u32,
    file_len: u32,
    memory_len: u32,
    flags: u32,
}

/// `bytes` の `at` にあるプログラムヘッダ。
///
/// # 契約
/// - 拒む: `bytes` の外へ出れば `None`
/// - 後: `at` にあるプログラムヘッダの、種類・位置・仮想の番地・ファイルの長さ・メモリの長さ・旗
///
/// 篩型で絞らない: 位置はどの値でも (外なら None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<ProgramHeader>)]
fn program_header(bytes: &[u8], at: usize) -> Option<ProgramHeader> {
    let field = |index: usize| word(bytes, at.checked_add(index)?);
    Some(ProgramHeader { kind: field(0)?, offset: field(4)?, address: field(8)?, file_len: field(16)?, memory_len: field(20)?, flags: field(24)? })
}

/// 区画の旗の権限。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限。x86 のページは、書けるか実行できれば読める @test(sake-linux elf::tests::protections_follow_the_flags)
///
/// 篩型で絞らない: 旗はどのビットの組でも (知らないビットは見ない)
#[flux_rs::spec(fn(u32) -> Prot)]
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
#[flux_rs::spec(fn(&[u8], ProgramHeader, u32) -> Result<Segment, ElfError>)]
fn segment(exe: &[u8], header: ProgramHeader, limit: u32) -> Result<Segment, ElfError> {
    let (address, offset) = (u64::from(header.address), u64::from(header.offset));
    let (file_len, memory_len) = (u64::from(header.file_len), u64::from(header.memory_len));
    let start = page_down(address);
    let lead = address.wrapping_sub(start);
    let memory_end = page_up(address.saturating_add(memory_len));
    if file_len > memory_len || memory_end > u64::from(limit) || (file_len > 0 && offset.wrapping_sub(page_down(offset)) != lead) {
        return Err(Malformed::Segment.into());
    }
    let first = Va::new(u32::try_from(start).map_err(|_| Malformed::Segment)?);
    let prot = protection(header.flags);
    if file_len == 0 {
        let zeroes = u32::try_from(memory_end.wrapping_sub(start)).map_err(|_| Malformed::Segment)?;
        return Ok(Segment { start: first, contents: Vec::new(), zeroes, prot });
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
    let zeroes = u32::try_from(memory_end.saturating_sub(start.saturating_add(shown))).map_err(|_| Malformed::Segment)?;
    Ok(Segment { start: first, contents, zeroes, prot })
}

/// 実行ファイル `exe` を読む。区画は `limit` より前に置けるものだけを受け付ける。
///
/// # 契約
/// - 拒む: ELF でない・i386 でない・表や区画が正しくないなら `Malformed`、番地の決まっていないもの・動的リンク・ファイルの後ろを見せる区画なら `Unsupported` @test(sake-linux elf::tests::other_files_are_refused_with_their_reason) @test(sake-linux elf::tests::any_bytes_parse_without_panicking)
/// - 後: 入口、メモリの中のプログラムヘッダ、番地の昇順で重ならない区画、メモリの部分の終わり、スタックの印 @test(sake-linux elf::tests::a_segment_shows_whole_file_pages)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], u32) -> Result<Image, ElfError>)]
pub fn parse(exe: &[u8], limit: u32) -> Result<Image, ElfError> {
    let head = exe.get(..HEADER).ok_or(Malformed::Magic)?;
    if head.get(..4) != Some(b"\x7FELF") {
        return Err(Malformed::Magic.into());
    }
    let kind = half(head, 16);
    let native = head.get(4) == Some(&CLASS_32) && head.get(5) == Some(&DATA_LITTLE) && half(head, 18) == Some(EM_386);
    if !native || (kind != Some(ET_EXEC) && kind != Some(ET_DYN)) {
        return Err(Malformed::Machine.into());
    }
    let (Some(entry), Some(table), Some(size), Some(count)) = (word(head, 24), word(head, 28), half(head, 42), half(head, 44)) else {
        return Err(Malformed::Magic.into());
    };
    if size != PROGRAM_HEADER || count == 0 {
        return Err(Malformed::ProgramHeaders.into());
    }
    let mut headers = Vec::with_capacity(usize::from(count));
    for index in 0..count {
        let at = host_len(table).checked_add(usize::from(index).saturating_mul(usize::from(PROGRAM_HEADER))).ok_or(Malformed::ProgramHeaders)?;
        headers.push(program_header(exe, at).ok_or(Malformed::ProgramHeaders)?);
    }
    if headers.iter().any(|header| header.kind == PT_INTERP) {
        return Err(ElfError::Unsupported(Feature::Interpreter));
    }
    if kind == Some(ET_DYN) {
        return Err(ElfError::Unsupported(Feature::PositionIndependent));
    }
    let mut image = Image { entry: Va::new(entry), headers: Va::new(0), header_count: count, segments: Vec::new(), end: Va::new(0), stack: StackMark::Absent };
    for header in headers {
        if header.kind == PT_GNU_STACK {
            image.stack = if header.flags & PF_X == 0 { StackMark::Data } else { StackMark::Executable };
        }
        if header.kind != PT_LOAD || header.memory_len == 0 {
            continue;
        }
        image.segments.push(segment(exe, header, limit)?);
        // 番地の上限の中なので溢れない。
        image.end = image.end.max(Va::new(header.address.saturating_add(header.memory_len)));
        if let Some(into) = table.checked_sub(header.offset).filter(|into| *into < header.file_len) {
            image.headers = Va::new(header.address.saturating_add(into));
        }
    }
    image.segments.sort_by_key(|segment| segment.start);
    let mut free = 0u64;
    for segment in &image.segments {
        let start = u64::from(segment.start.get());
        if start < free {
            return Err(Malformed::Overlap.into());
        }
        free = start.saturating_add(len64(segment.contents.len())).saturating_add(u64::from(segment.zeroes));
    }
    if image.segments.is_empty() {
        return Err(Malformed::Segment.into());
    }
    Ok(image)
}
