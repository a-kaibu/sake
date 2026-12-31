//! ELF ヘッダとプログラムヘッダの欄を読む。

use kome::AddrWidth;

use crate::abi::Abi;
use super::{CLASS_32, CLASS_64, DATA_LITTLE, EM_386, EM_AARCH64, EM_X86_64};

/// `bytes` の `at` から 16 ビット。
pub(super) fn half(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_le_bytes)
}

/// `bytes` の `at` から 32 ビット。
pub(super) fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

/// `bytes` の `at` から、幅 `width` の番地か長さ。
///
/// # 契約
/// - 拒む: `bytes` の外へ出れば `None`
/// - 後: `at` からの 32 ビットか 64 ビット (リトルエンディアン) @test(sake-linux elf::tests::a_segment_shows_whole_file_pages)
pub(super) fn wide(bytes: &[u8], at: usize, width: AddrWidth) -> Option<u64> {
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
pub(super) struct Header {
    pub(super) entry: u64,
    /// プログラムヘッダの表の、ファイルの中の位置。
    pub(super) table: u64,
    /// プログラムヘッダ一つの長さ。
    pub(super) size: u16,
    /// プログラムヘッダの数。
    pub(super) count: u16,
}

/// `exe` の ELF ヘッダ。
///
/// # 契約
/// - 拒む: `exe` がヘッダより短ければ `None`
/// - 後: 入口、プログラムヘッダの表の位置・一つの長さ・数 @test(sake-linux elf::tests::other_files_are_refused_with_their_reason)
pub(super) fn header(exe: &[u8], width: AddrWidth) -> Option<Header> {
    let (table, size, count, len) = match width {
        AddrWidth::Bits32 => (28, 42, 44, 52),
        AddrWidth::Bits64 => (32, 54, 56, 64),
    };
    let head = exe.get(..len)?;
    Some(Header { entry: wide(head, 24, width)?, table: wide(head, table, width)?, size: half(head, size)?, count: half(head, count)? })
}

/// プログラムヘッダ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ProgramHeader {
    pub(super) kind: u32,
    pub(super) offset: u64,
    pub(super) address: u64,
    pub(super) file_len: u64,
    pub(super) memory_len: u64,
    pub(super) flags: u32,
    pub(super) align: u64,
}

/// `bytes` の `at` にあるプログラムヘッダ。
pub(super) fn program_header(bytes: &[u8], at: usize, width: AddrWidth) -> Option<ProgramHeader> {
    let (offset, address, file_len, memory_len, flags, align) = match width {
        AddrWidth::Bits32 => (4, 8, 16, 20, 24, 28),
        AddrWidth::Bits64 => (8, 16, 32, 40, 4, 48),
    };
    let field = |index: usize| wide(bytes, at.checked_add(index)?, width);
    Some(ProgramHeader { kind: word(bytes, at)?, offset: field(offset)?, address: field(address)?, file_len: field(file_len)?, memory_len: field(memory_len)?, flags: word(bytes, at.checked_add(flags)?)?, align: field(align)? })
}

/// `abi` の、ELF のクラスと CPU の番号。
///
/// # 契約
/// - 後: i386 は 32 ビットの 3、Arm64 は 64 ビットの 183、x86-64 は 64 ビットの 62 @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
#[flux_rs::spec(fn(Abi) -> (u8{v: v == 1 || v == 2}, u16{v: v == 3 || v == 62 || v == 183}))]
pub(super) const fn identity(abi: Abi) -> (u8, u16) {
    match abi {
        Abi::I386 => (CLASS_32, EM_386),
        Abi::Arm64 => (CLASS_64, EM_AARCH64),
        Abi::X64 => (CLASS_64, EM_X86_64),
    }
}

/// 実行ファイル `exe` の種類。
///
/// # 契約
/// - 拒む: ELF でないか、動かせる CPU のものでなければ `None` @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
/// - 後: ヘッダの名乗る種類 @test(sake-linux elf::tests::the_machine_is_read_from_the_header)
#[must_use]
pub fn machine(exe: &[u8]) -> Option<Abi> {
    if exe.get(..4) != Some(b"\x7FELF") || exe.get(5) != Some(&DATA_LITTLE) {
        return None;
    }
    [Abi::I386, Abi::Arm64, Abi::X64].into_iter().find(|abi| {
        let (class, number) = identity(*abi);
        exe.get(4) == Some(&class) && half(exe, 18) == Some(number)
    })
}
