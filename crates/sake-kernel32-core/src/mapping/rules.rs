//! CreateFileMapping の保護の指定、OpenFileMapping の権利、MapViewOfFile のアクセスの規則。

use sake_winapi::error::WinError;

use crate::cases::Kernel32Case;
use crate::handles::SectionRights;
use crate::sync::{SectionProtect, ViewKind};
use crate::thread::frames::Clear;
use crate::counts::Word;

/// SEC_COMMIT
pub(crate) const SEC_COMMIT: u32 = 0x800_0000;

/// SEC_RESERVE
pub(crate) const SEC_RESERVE: u32 = 0x400_0000;

/// SEC_IMAGE
pub(crate) const SEC_IMAGE: u32 = 0x100_0000;

/// SEC_NOCACHE
pub(crate) const SEC_NOCACHE: u32 = 0x1000_0000;

/// PAGE_GUARD
pub(crate) const PAGE_GUARD: u32 = 0x100;

/// FILE_MAP_COPY (SECTION_QUERY と同じ値)
pub(crate) const FILE_MAP_COPY: u32 = 0x1;

/// FILE_MAP_WRITE
pub(crate) const FILE_MAP_WRITE: u32 = 0x2;

/// FILE_MAP_READ
pub(crate) const FILE_MAP_READ: u32 = 0x4;

/// FILE_MAP_READ | FILE_MAP_WRITE
pub(crate) const FILE_MAP_READ_WRITE: u32 = 0x6;

/// FILE_MAP_EXECUTE (SECTION_MAP_EXECUTE_EXPLICIT)
pub(crate) const FILE_MAP_EXECUTE: u32 = 0x20;

/// FILE_MAP_ALL_ACCESS
pub(crate) const FILE_MAP_ALL_ACCESS: u32 = 0xF_001F;

/// ERROR_MAPPED_ALIGNMENT
pub(crate) const MAPPED_ALIGNMENT: WinError = WinError::code::<1132>();

/// ERROR_BAD_EXE_FORMAT
pub(crate) const BAD_EXE_FORMAT: WinError = WinError::code::<193>();

/// 見え方の先頭と位置の揃え (確保の粒度)。
pub(crate) const VIEW_ALIGN: u32 = 0x1_0000;

/// CreateFileMappingA の保護の指定の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionSpec {
    /// 扱える指定: 写像の権限と、SEC_RESERVE (ページを予約だけで始める) か。
    Valid(SectionProtect, bool),
    /// Windows が拒む指定と、その最後のエラー。
    Refused(WinError),
    /// 測っていない指定。
    Unsupported(Kernel32Case),
}

/// CreateFileMappingA の保護の指定 (`PAGE_*` と `SEC_*` の組) を解釈する。
///
/// # 契約
/// - 後: 下の 8 ビットが PAGE_READONLY・READWRITE・WRITECOPY・EXECUTE_READ・EXECUTE_READWRITE で、上が 0・SEC_COMMIT・SEC_RESERVE なら扱える (SEC_RESERVE はページを予約だけで始める)。PAGE_NOACCESS と 0 は INVALID_PARAMETER。PAGE_READWRITE との SEC_RESERVE|SEC_COMMIT・SEC_NOCACHE・PAGE_GUARD は INVALID_PARAMETER、SEC_IMAGE は BAD_EXE_FORMAT (guest/filemap.golden の create.*、guest/filemap2.golden の flags.*)。他の組は測っていない @kani(section_specs_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn section_spec(value: u32) -> SectionSpec {
    let flags = Clear { flags: value, mask: 0xFF }.apply();
    let page = match Word(value).low_byte() {
        0x02 => Some(SectionProtect::ReadOnly),
        0x04 => Some(SectionProtect::ReadWrite),
        0x08 => Some(SectionProtect::WriteCopy),
        0x20 => Some(SectionProtect::ExecuteRead),
        0x40 => Some(SectionProtect::ExecuteReadWrite),
        0x00 | 0x01 if flags == 0 => return SectionSpec::Refused(WinError::INVALID_PARAMETER),
        _ => None,
    };
    let Some(page) = page else { return SectionSpec::Unsupported(Kernel32Case::UnmeasuredSectionProtect) };
    match flags {
        0 | SEC_COMMIT => SectionSpec::Valid(page, false),
        SEC_RESERVE => SectionSpec::Valid(page, true),
        _ if !matches!(page, SectionProtect::ReadWrite) => SectionSpec::Unsupported(Kernel32Case::UnmeasuredSectionProtect),
        0xC00_0000 | SEC_NOCACHE | PAGE_GUARD => SectionSpec::Refused(WinError::INVALID_PARAMETER),
        SEC_IMAGE => SectionSpec::Refused(BAD_EXE_FORMAT),
        _ => SectionSpec::Unsupported(Kernel32Case::UnmeasuredSectionProtect),
    }
}

/// OpenFileMappingA の権利の解釈。
///
/// # 契約
/// - 拒む: 他の権利は測っていない (None)
/// - 後: FILE_MAP_ALL_ACCESS はどの見え方も、FILE_MAP_READ と FILE_MAP_COPY は読む見え方だけ、FILE_MAP_WRITE は読み書きの見え方だけ、その両方はどちらも許す @kani(view_accesses_follow_the_measured_table) @test(sake::guests sharemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn open_rights(access: u32) -> Option<SectionRights> {
    match access {
        FILE_MAP_ALL_ACCESS => Some(SectionRights::All),
        FILE_MAP_READ | FILE_MAP_COPY => Some(SectionRights::Read),
        FILE_MAP_WRITE => Some(SectionRights::Write),
        FILE_MAP_READ_WRITE => Some(SectionRights::ReadWrite),
        _ => None,
    }
}

/// MapViewOfFile のアクセスから、求める見え方。
///
/// # 契約
/// - 拒む: EXECUTE だけと他のビットは測っていない (None)
/// - 後: 0 は NOACCESS。FILE_MAP_ALL_ACCESS は読み書き。WRITE を含めば読み書き (EXECUTE と組めば実行も)、READ を含めば読むだけ (EXECUTE と組めば実行も)、COPY だけなら書くまで共有 (EXECUTE と組めば実行も) (guest/filemap2.golden の rw.*・xrw.*) @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn view_kind(access: u32) -> Option<ViewKind> {
    if access == FILE_MAP_ALL_ACCESS {
        return Some(ViewKind::Write);
    }
    if access & !(FILE_MAP_COPY | FILE_MAP_WRITE | FILE_MAP_READ | FILE_MAP_EXECUTE) != 0 {
        return None;
    }
    let execute = access & FILE_MAP_EXECUTE != 0;
    Some(match (access & FILE_MAP_WRITE != 0, access & FILE_MAP_READ != 0, access & FILE_MAP_COPY != 0, execute) {
        (true, _, _, false) => ViewKind::Write,
        (true, _, _, true) => ViewKind::ExecuteWrite,
        (false, true, _, false) => ViewKind::Read,
        (false, true, _, true) => ViewKind::ExecuteRead,
        (false, false, true, false) => ViewKind::Copy,
        (false, false, true, true) => ViewKind::ExecuteCopy,
        (false, false, false, false) => ViewKind::NoAccess,
        (false, false, false, true) => return None,
    })
}

/// 見え方を置けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    /// 置ける。
    Yes,
    /// ERROR_ACCESS_DENIED。
    Denied,
    /// 測っていない組。
    Unmeasured,
}

/// 写像の権限 `section` とハンドルの権利 `rights` で、見え方 `kind` を置けるか。
///
/// # 契約
/// - 後: 測った組の答え: READWRITE の写像は NOACCESS・読む・読み書き・書くまで共有を許し、実行して読むのは拒む。EXECUTE_READWRITE の写像は NOACCESS の他を許す。EXECUTE_READ の写像は読む・実行して読む・書くまで共有を許し、読み書きを拒む。READONLY と WRITECOPY の写像は読む・書くまで共有を許し、読み書きを拒み、READONLY は実行して読むのも拒む (guest/filemapro.golden の whole.execute)。読むだけのハンドルは読む・書くまで共有を許して読み書きを拒み、書くだけのハンドルはその逆 (guest/sharemap.golden の open.*)。(guest/filemap.golden の readonly.*・writecopy.*・view.execute、guest/filemap2.golden の rw.*・xrw.*・xr.*・wc.*・open.*)。他は測っていない @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn allowed(section: SectionProtect, rights: SectionRights, kind: ViewKind) -> Allowed {
    let by_section = match (section, kind) {
        (SectionProtect::ReadWrite, ViewKind::NoAccess | ViewKind::Read | ViewKind::Write | ViewKind::Copy)
        | (SectionProtect::ExecuteReadWrite, ViewKind::Read | ViewKind::Write | ViewKind::ExecuteRead | ViewKind::ExecuteWrite | ViewKind::Copy | ViewKind::ExecuteCopy)
        | (SectionProtect::ExecuteRead, ViewKind::Read | ViewKind::ExecuteRead | ViewKind::Copy)
        | (SectionProtect::ReadOnly | SectionProtect::WriteCopy, ViewKind::Read | ViewKind::Copy) => Allowed::Yes,
        (SectionProtect::ReadWrite | SectionProtect::ReadOnly, ViewKind::ExecuteRead)
        | (SectionProtect::ExecuteRead | SectionProtect::ReadOnly | SectionProtect::WriteCopy, ViewKind::Write) => Allowed::Denied,
        (SectionProtect::ReadWrite, ViewKind::ExecuteWrite | ViewKind::ExecuteCopy)
        | (SectionProtect::ExecuteReadWrite, ViewKind::NoAccess)
        | (SectionProtect::ExecuteRead | SectionProtect::ReadOnly, ViewKind::NoAccess | ViewKind::ExecuteWrite | ViewKind::ExecuteCopy)
        | (SectionProtect::WriteCopy, ViewKind::NoAccess | ViewKind::ExecuteRead | ViewKind::ExecuteWrite | ViewKind::ExecuteCopy) => Allowed::Unmeasured,
    };
    let by_rights = match (rights, kind) {
        (SectionRights::All, _)
        | (SectionRights::Read, ViewKind::Read | ViewKind::Copy)
        | (SectionRights::Write, ViewKind::Write)
        | (SectionRights::ReadWrite, ViewKind::Read | ViewKind::Write | ViewKind::Copy) => Allowed::Yes,
        (SectionRights::Read, ViewKind::Write) | (SectionRights::Write, ViewKind::Read | ViewKind::Copy) => Allowed::Denied,
        (SectionRights::Read | SectionRights::Write | SectionRights::ReadWrite, ViewKind::NoAccess | ViewKind::ExecuteRead | ViewKind::ExecuteWrite | ViewKind::ExecuteCopy) => Allowed::Unmeasured,
    };
    match (by_section, by_rights) {
        (Allowed::Unmeasured, _) | (_, Allowed::Unmeasured) => Allowed::Unmeasured,
        (Allowed::Denied, _) | (_, Allowed::Denied) => Allowed::Denied,
        (Allowed::Yes, Allowed::Yes) => Allowed::Yes,
    }
}

