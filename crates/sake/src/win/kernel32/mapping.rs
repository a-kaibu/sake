//! 名前の付いた共有メモリ (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile・MapViewOfFileEx・
//! UnmapViewOfFile)。
//!
//! 写像 (セクション) はページファイルを裏にする kome の一つの実体で、見え方 (view) はその実体を利用者の範囲へ
//! 置いたマッピング。同じ写像の見え方は同じ内容を共有し、FILE_MAP_COPY の見え方は kome の書き込み時の複製の
//! 権限で置くので、書いたページだけがそのプロセスの新しい実体へ写る (guest/filemap.golden の view.copy.*)。
//! 名前は [`crate::win::kernel32::objects`] の名前空間にあり、最後のハンドルが閉じると消える。写像そのものは
//! 見え方が残る間は生きる (guest/filemap2.golden の views_only.*)。見え方の置き方・外し方・VirtualQuery の
//! 見え方は [`crate::win::kernel32::vm`] の見え方の部分にある。
//!
//! 規則は全て Windows 実機で測った (guest/filemap.golden・guest/filemap2.golden)。ファイルを裏にする写像は
//! 扱わない場合として止める。

use std::collections::{BTreeMap, BTreeSet};

use kome::{BackingId, ProcessId, Prot};

use crate::end::End;
use crate::guest::{PAGE, align_up};
use crate::host::FoldedPath;
use crate::win::{Answered, Reply};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::objects::{self, Closed, Name, ObjectName, Shared};
use crate::win::state;

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "CreateFileMappingA", create_file_mapping_a),
    api!(Kernel32, "CreateFileMappingW", create_file_mapping_w),
    api!(Kernel32, "OpenFileMappingA", open_file_mapping_a),
    api!(Kernel32, "MapViewOfFile", map_view_of_file),
    api!(Kernel32, "MapViewOfFileEx", map_view_of_file_ex),
    api!(Kernel32, "UnmapViewOfFile", unmap_view_of_file),
];

/// INVALID_HANDLE_VALUE (ページファイルの写像)。
const INVALID_HANDLE_VALUE: u32 = u32::MAX;
/// SEC_COMMIT
const SEC_COMMIT: u32 = 0x800_0000;
/// SEC_RESERVE
const SEC_RESERVE: u32 = 0x400_0000;
/// SEC_IMAGE
const SEC_IMAGE: u32 = 0x100_0000;
/// SEC_NOCACHE
const SEC_NOCACHE: u32 = 0x1000_0000;
/// PAGE_GUARD
const PAGE_GUARD: u32 = 0x100;
/// FILE_MAP_COPY (SECTION_QUERY と同じ値)
const FILE_MAP_COPY: u32 = 0x1;
/// FILE_MAP_WRITE
const FILE_MAP_WRITE: u32 = 0x2;
/// FILE_MAP_READ
const FILE_MAP_READ: u32 = 0x4;
/// FILE_MAP_EXECUTE (SECTION_MAP_EXECUTE_EXPLICIT)
const FILE_MAP_EXECUTE: u32 = 0x20;
/// FILE_MAP_ALL_ACCESS
const FILE_MAP_ALL_ACCESS: u32 = 0xF_001F;
/// ERROR_MAPPED_ALIGNMENT
const MAPPED_ALIGNMENT: WinError = WinError::code::<1132>();
/// ERROR_BAD_EXE_FORMAT
const BAD_EXE_FORMAT: WinError = WinError::code::<193>();
/// 見え方の先頭と位置の揃え (確保の粒度)。
const VIEW_ALIGN: u32 = 0x1_0000;

/// 写像の鍵 (プロセスの中で写像を一つに決める番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SectionKey(u32);

#[cfg(kani)]
impl SectionKey {
    /// 証明で使う番号 `number` の写像の鍵。
    pub(in crate::win) const fn proof(number: u32) -> SectionKey {
        SectionKey(number)
    }
}

/// 写像の権限 (CreateFileMappingA の保護の指定の PAGE_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionProtect {
    /// PAGE_READONLY
    ReadOnly,
    /// PAGE_READWRITE
    ReadWrite,
    /// PAGE_WRITECOPY
    WriteCopy,
    /// PAGE_EXECUTE_READ
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    ExecuteReadWrite,
}

/// 見え方の権限 (MapViewOfFile のアクセスから決まる、VirtualQuery の AllocationProtect)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    /// アクセス 0 (PAGE_NOACCESS)。
    NoAccess,
    /// 読むだけ (PAGE_READONLY)。
    Read,
    /// 読み書き (PAGE_READWRITE)。
    Write,
    /// 読んで実行 (PAGE_EXECUTE_READ)。
    ExecuteRead,
    /// 読み書きと実行 (PAGE_EXECUTE_READWRITE)。
    ExecuteWrite,
    /// 書くまで共有 (PAGE_WRITECOPY)。
    Copy,
    /// 書くまで共有して実行 (PAGE_EXECUTE_WRITECOPY)。
    ExecuteCopy,
}

impl ViewKind {
    /// VirtualQuery の見え方の `PAGE_*`。
    ///
    /// # 契約
    /// - 後: NOACCESS 1、READONLY 2、READWRITE 4、WRITECOPY 8、EXECUTE_READ 0x20、EXECUTE_READWRITE 0x40、EXECUTE_WRITECOPY 0x80 (guest/filemap2.golden の rw.*・xrw.*) @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
    #[flux_rs::sig(fn(ViewKind) -> u32)]
    pub(in crate::win) const fn value(self) -> u32 {
        match self {
            ViewKind::NoAccess => 0x01,
            ViewKind::Read => 0x02,
            ViewKind::Write => 0x04,
            ViewKind::Copy => 0x08,
            ViewKind::ExecuteRead => 0x20,
            ViewKind::ExecuteWrite => 0x40,
            ViewKind::ExecuteCopy => 0x80,
        }
    }

    /// 見え方を置く kome の権限 (書くまで共有する見え方は書き込み時の複製)。
    ///
    /// # 契約
    /// - 後: NOACCESS は無し、読むだけは読み、読み書きは読み書き、実行はそれに実行を足し、書くまで共有は読み (と実行) の書き込み時の複製 @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
    pub(in crate::win) const fn prot(self) -> Prot {
        match self {
            ViewKind::NoAccess => Prot::NONE,
            ViewKind::Read => Prot::READ,
            ViewKind::Write => Prot::READ_WRITE,
            ViewKind::ExecuteRead => Prot::READ_EXECUTE,
            ViewKind::ExecuteWrite => Prot::READ_WRITE_EXECUTE,
            ViewKind::Copy => Prot::READ.copy_on_write(),
            ViewKind::ExecuteCopy => Prot::READ_EXECUTE.copy_on_write(),
        }
    }
}

/// CreateFileMappingA の保護の指定の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum SectionSpec {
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
///
/// 篩型で絞らない: 指定はビットの集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(u32) -> SectionSpec)]
pub(in crate::win) const fn section_spec(value: u32) -> SectionSpec {
    let flags = value & !0xFF;
    let page = match value & 0xFF {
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

/// ハンドルが許す見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionRights {
    /// 作ったハンドルか FILE_MAP_ALL_ACCESS で開いたハンドル: どの見え方も。
    All,
    /// FILE_MAP_READ か FILE_MAP_COPY で開いたハンドル (kernel32 は FILE_MAP_COPY を FILE_MAP_READ で開く。
    /// guest/filemap2.golden の open.copy.view_read)。
    Read,
}

/// OpenFileMappingA の権利の解釈。
///
/// # 契約
/// - 拒む: 他の権利は測っていない (None)
/// - 後: FILE_MAP_ALL_ACCESS はどの見え方も、FILE_MAP_READ と FILE_MAP_COPY は読む見え方だけを許す @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 権利はビットの集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(u32) -> Option<SectionRights>)]
pub(in crate::win) const fn open_rights(access: u32) -> Option<SectionRights> {
    match access {
        FILE_MAP_ALL_ACCESS => Some(SectionRights::All),
        FILE_MAP_READ | FILE_MAP_COPY => Some(SectionRights::Read),
        _ => None,
    }
}

/// MapViewOfFile のアクセスから、求める見え方。
///
/// # 契約
/// - 拒む: EXECUTE だけと他のビットは測っていない (None)
/// - 後: 0 は NOACCESS。FILE_MAP_ALL_ACCESS は読み書き。WRITE を含めば読み書き (EXECUTE と組めば実行も)、READ を含めば読むだけ (EXECUTE と組めば実行も)、COPY だけなら書くまで共有 (EXECUTE と組めば実行も) (guest/filemap2.golden の rw.*・xrw.*) @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
///
/// 篩型で絞らない: アクセスはビットの集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(u32) -> Option<ViewKind>)]
pub(in crate::win) const fn view_kind(access: u32) -> Option<ViewKind> {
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
pub(in crate::win) enum Allowed {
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
/// - 後: 測った組の答え: READWRITE の写像は NOACCESS・読む・読み書き・書くまで共有を許し、実行して読むのは拒む。EXECUTE_READWRITE の写像は NOACCESS の他を許す。EXECUTE_READ の写像は読む・実行して読む・書くまで共有を許し、読み書きを拒む。READONLY と WRITECOPY の写像は読む・書くまで共有を許し、読み書きを拒み、READONLY は実行して読むのも拒む (guest/filemapro.golden の whole.execute)。読むだけのハンドルは読む・書くまで共有を許し、読み書きを拒む (guest/filemap.golden の readonly.*・writecopy.*・view.execute、guest/filemap2.golden の rw.*・xrw.*・xr.*・wc.*・open.*)。他は測っていない @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
pub(in crate::win) const fn allowed(section: SectionProtect, rights: SectionRights, kind: ViewKind) -> Allowed {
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
        (SectionRights::All, _) | (SectionRights::Read, ViewKind::Read | ViewKind::Copy) => Allowed::Yes,
        (SectionRights::Read, ViewKind::Write) => Allowed::Denied,
        (SectionRights::Read, ViewKind::NoAccess | ViewKind::ExecuteRead | ViewKind::ExecuteWrite | ViewKind::ExecuteCopy) => Allowed::Unmeasured,
    };
    match (by_section, by_rights) {
        (Allowed::Unmeasured, _) | (_, Allowed::Unmeasured) => Allowed::Unmeasured,
        (Allowed::Denied, _) | (_, Allowed::Denied) => Allowed::Denied,
        (Allowed::Yes, Allowed::Yes) => Allowed::Yes,
    }
}

/// 見え方の範囲の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Span {
    /// 写像の中の位置と、見え方の長さ (ページの倍数)。
    Valid(u32, u32),
    /// Windows が拒む範囲と、その最後のエラー。
    Refused(WinError),
    /// 測っていない範囲。
    Unmeasured,
}

/// 大きさ `len` の写像 (`exact` ならファイルを裏にする) の、位置 `offset` から `size` バイト (0 は終わりまで) の見え方。
///
/// # 契約
/// - 前: `len` は 0 でない @caller
/// - 後: 位置が 64 KiB の倍数でなければ MAPPED_ALIGNMENT、写像の大きさを越える位置か範囲は ACCESS_DENIED。長さはページへ切り上げ、0 は写像の終わり (ページへ切り上げた終わり) まで (guest/filemap.golden の view.offset*・view.too_long・view.odd_size、guest/filemap2.golden の odd.*)。写像の大きさとページの切り上げの間で終わる範囲は、ファイルを裏にする写像なら ACCESS_DENIED (guest/filemapro.golden の whole.past_end_in_page)、ページファイルの写像は測っていない。揃っていなくて越える位置と、写像の終わりちょうどの位置は測っていない @kani(view_spans_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32, u32, bool) -> Span)]
pub(in crate::win) const fn span(len: u32, offset: u32, size: u32, exact: bool) -> Span {
    let past = offset > len;
    if !offset.is_multiple_of(VIEW_ALIGN) {
        return if past { Span::Unmeasured } else { Span::Refused(MAPPED_ALIGNMENT) };
    }
    if past {
        return Span::Refused(WinError::ACCESS_DENIED);
    }
    if offset == len {
        return Span::Unmeasured;
    }
    let Some(whole) = align_up(len, PAGE) else { return Span::Unmeasured };
    let end = if size == 0 {
        whole
    } else {
        match offset.checked_add(size) {
            Some(end) if end <= len => end,
            Some(end) if end <= whole && !exact => return Span::Unmeasured,
            Some(_) | None => return Span::Refused(WinError::ACCESS_DENIED),
        }
    };
    match align_up(end, PAGE) {
        Some(end) => Span::Valid(offset, end.wrapping_sub(offset)),
        None => Span::Unmeasured,
    }
}

/// 一つの写像。
#[derive(Debug)]
pub(in crate::win) struct Section {
    /// 内容の実体 (ページへ切り上げた大きさ)。
    pub(in crate::win) backing: BackingId,
    /// 実体の参照を持つプロセス。
    holder: ProcessId,
    /// 写像の大きさ (CreateFileMappingA の大きさ、バイト)。
    pub(in crate::win) len: u32,
    /// 写像の権限。
    pub(in crate::win) protect: SectionProtect,
    /// SEC_RESERVE で作った (ページは確定するまで予約だけ)。
    pub(in crate::win) reserve: bool,
    /// SEC_RESERVE の写像の、確定したページ (写像の中の位置)。
    pub(in crate::win) committed: BTreeSet<u32>,
    /// 置いている見え方の数。
    pub(in crate::win) views: u32,
    /// ハンドルがまだ開いている。
    handles_open: bool,
    /// 裏のファイルの道筋 (ページファイルの写像は None)。
    file: Option<FoldedPath>,
}

/// プロセスの写像の表。
#[derive(Debug, Default)]
pub(in crate::win) struct Mappings {
    /// 鍵から写像へ。
    sections: BTreeMap<SectionKey, Section>,
    /// 次の鍵の番号。
    next: u32,
}

impl Mappings {
    /// 鍵の写像。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap::the_default_host_matches_windows)
    pub(in crate::win) fn get(&self, key: SectionKey) -> Option<&Section> {
        self.sections.get(&key)
    }

    /// 鍵の写像 (変えるため)。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ None
    /// - 後: その写像 @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self.sections
    pub(in crate::win) fn get_mut(&mut self, key: SectionKey) -> Option<&mut Section> {
        self.sections.get_mut(&key)
    }

    /// 道筋 `path` のファイルを裏にする写像のうち最も大きいものの大きさ。
    ///
    /// # 契約
    /// - 拒む: そのファイルを裏にする写像が無ければ `None`
    /// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(&Self, &FoldedPath) -> Option<u32>)]
    pub(in crate::win) fn largest_on(&self, path: &FoldedPath) -> Option<u32> {
        let mut largest = None;
        for section in self.sections.values() {
            if section.file.as_ref() == Some(path) {
                largest = largest.max(Some(section.len));
            }
        }
        largest
    }

    /// 新しい写像を表に入れて鍵を返す。
    ///
    /// # 契約
    /// - 拒む: 鍵の番号が尽きれば `state` の失敗 (何も変えない)
    /// - 後: ハンドルが開いていて見え方の無い写像を、新しい鍵で入れた @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写像の大きさを覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, ProcessId, u32, SectionProtect, bool, Option<FoldedPath>) -> Result<SectionKey, End>)]
    fn insert(&mut self, backing: BackingId, holder: ProcessId, len: u32, protect: SectionProtect, reserve: bool, file: Option<FoldedPath>) -> Result<SectionKey, End> {
        let key = SectionKey(self.next);
        self.next = self.next.checked_add(1).ok_or(state("写像の鍵の番号"))?;
        self.sections.insert(key, Section { backing, holder, len, protect, reserve, committed: BTreeSet::new(), views: 0, handles_open: true, file });
        Ok(key)
    }

    /// 最後のハンドルが閉じたことを覚え、見え方も無ければ写像を表から外して返す (実体の参照は caller が放す)。
    ///
    /// # 契約
    /// - 拒む: 写像が無ければ `state` の失敗
    /// - 後: ハンドルは閉じた。見え方が無ければ表から外した写像 (実体と持ち主) @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn handles_closed(&mut self, key: SectionKey) -> Result<Option<(BackingId, ProcessId)>, End> {
        let section = self.sections.get_mut(&key).ok_or(state("閉じる写像が無い"))?;
        section.handles_open = false;
        Ok(self.drop_unused(key))
    }

    /// 見え方を一つ外したことを数え、ハンドルも見え方も無ければ写像を表から外して返す。
    ///
    /// # 契約
    /// - 拒む: 写像が無いか見え方の数が 0 なら `state` の失敗
    /// - 後: 見え方の数が一つ減る。ハンドルも見え方も無ければ表から外した写像 (実体と持ち主) @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn view_removed(&mut self, key: SectionKey) -> Result<Option<(BackingId, ProcessId)>, End> {
        let section = self.sections.get_mut(&key).ok_or(state("見え方の写像が無い"))?;
        section.views = section.views.checked_sub(1).ok_or(state("写像の見え方の数"))?;
        Ok(self.drop_unused(key))
    }

    /// ハンドルも見え方も無い写像を表から外す。
    ///
    /// # 契約
    /// - 拒む: ハンドルか見え方が残れば None (何も変えない)
    /// - 後: ハンドルも見え方も無い写像を表から外し、その実体と持ち主 @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: self
    fn drop_unused(&mut self, key: SectionKey) -> Option<(BackingId, ProcessId)> {
        let unused = self.sections.get(&key).is_some_and(|section| !section.handles_open && section.views == 0);
        if !unused {
            return None;
        }
        self.sections.remove(&key).map(|section| (section.backing, section.holder))
    }
}

/// `CreateFileMappingA`。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前と [`create_mapping`] の拒むもの
/// - 後: 既定の ANSI コードページの名前の [`create_mapping`] の答え @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_mapping`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_file_mapping_a(ctx: &mut Ctx<'_, '_, Kernel32>, (file, security, protect, high, low, name): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateFileMappingA";
    let name = objects::read_name(ctx, API, name)?;
    create_mapping(ctx, API, [file, security, protect, high, low], name)
}

/// `CreateFileMappingW`。
///
/// # 契約
/// - 拒む: `read_name_wide` の拒む名前と [`create_mapping`] の拒むもの
/// - 後: UTF-16 の名前の [`create_mapping`] の答え (A 版の同じ名前と同じ写像) @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_mapping`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_file_mapping_w(ctx: &mut Ctx<'_, '_, Kernel32>, (file, security, protect, high, low, name): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateFileMappingW";
    let name = objects::read_name_wide(ctx, API, name)?;
    create_mapping(ctx, API, [file, security, protect, high, low], name)
}

/// 写像を作る (`[ファイル, セキュリティ属性, 保護の指定, 大きさの上位, 大きさの下位]`)。
///
/// # 契約
/// - 拒む: セキュリティ属性の指定、4 GiB 以上の大きさ、測っていない保護の指定、同じ名前の写像があるのに拒む指定なら `End`。実体の参照の失敗と [`create_backed`] の拒むものは `End`
/// - 後: 保護の指定を [`section_spec`] で解釈し、拒む指定は最後のエラーを付けて NULL。ファイルのハンドルなら [`create_backed`] の答え。ページファイルの大きさ 0 は ERROR_INVALID_PARAMETER で NULL、同じ名前の写像があれば (大きさと保護は見ずに) その新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS、同じ名前のイベント・mutex・セマフォがあれば ERROR_INVALID_HANDLE で NULL。無ければ 0 で埋めた写像を作ってハンドルを返し、最後のエラーは 0 (guest/filemap.golden の create.*・named.*)。資源が尽きれば ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写像を作った後でハンドルが尽きれば止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Name) -> Result<Reply, End>)]
fn create_mapping(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [file, security, protect, high, low]: [u32; 5], name: Name) -> Result<Reply, End> {
    if security != 0 {
        return Err(unsupported(api, Kernel32Case::SecurityAttributesGiven));
    }
    let name = name.given();
    let existing = name.as_ref().and_then(|name| ctx.dll().objects.find(name));
    let spec = match section_spec(protect) {
        SectionSpec::Unsupported(case) => return Err(unsupported(api, case)),
        SectionSpec::Refused(_) if existing.is_some() => return Err(unsupported(api, Kernel32Case::RefusedSpecForExistingName)),
        SectionSpec::Refused(error) => return ctx.fail(error, 0),
        SectionSpec::Valid(page, reserve) => (page, reserve),
    };
    if file != INVALID_HANDLE_VALUE && file != 0 {
        // ファイルを裏にする写像では SEC_RESERVE は効かない (guest/filemapro.golden の reserve)。
        return create_backed(ctx, api, [file, high, low], spec.0, name);
    }
    if high != 0 {
        return Err(unsupported(api, Kernel32Case::MappingOver4GiB));
    }
    if low == 0 {
        if existing.is_some() {
            return Err(unsupported(api, Kernel32Case::RefusedSpecForExistingName));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if let Some(shared) = existing {
        let answered = existing_name(ctx, shared)?;
        ctx.set_last_error(answered.error)?;
        return Ok(Reply::Return(answered.value));
    }
    let Some(whole) = align_up(low, PAGE) else { return Err(unsupported(api, Kernel32Case::MappingOver4GiB)) };
    let process = ctx.process();
    let Ok(backing) = ctx.env().create_shared(process, u64::from(whole))? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let handle = publish(ctx, backing, low, spec, name, None)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// 同じ名前のオブジェクト `shared` がもうあるときの写像の作成の答え。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: 写像ならその新しいハンドルと ERROR_ALREADY_EXISTS、他は 0 と ERROR_INVALID_HANDLE (guest/filemap.golden の named.*) @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを入れた後で登録が無いと分かれば止まる
fn existing_name(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared) -> Result<Answered, End> {
    match shared {
        Shared::Section(key) => Ok(Answered { value: section_handle(ctx, key, SectionRights::All)?.0, error: WinError::ALREADY_EXISTS }),
        Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_) => Ok(Answered { value: 0, error: WinError::INVALID_HANDLE }),
    }
}

/// 中身の入った実体 `backing` を、大きさ `len` の新しい写像として表と名前空間に入れ、そのハンドルを返す。
///
/// # 契約
/// - 前: `backing` は呼び出し元のプロセスが参照を持つ、`len` をページへ切り上げた大きさの実体。`name` の名前のオブジェクトは無い @caller
/// - 拒む: 鍵かハンドルが尽きれば `End`
/// - 後: 新しい写像とそのハンドル @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写像を入れた後でハンドルが尽きれば止まる
///
/// 篩型で絞らない: 大きさはどの値でも (写像の大きさを覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, BackingId, u32, (SectionProtect, bool), Option<ObjectName>, Option<FoldedPath>) -> Result<Handle, End>)]
fn publish(ctx: &mut Ctx<'_, '_, Kernel32>, backing: BackingId, len: u32, (protect, reserve): (SectionProtect, bool), name: Option<ObjectName>, file: Option<FoldedPath>) -> Result<Handle, End> {
    let process = ctx.process();
    let key = ctx.dll_mut().mappings.insert(backing, process, len, protect, reserve, file)?;
    let handle = ctx.parts().1.handles.insert(Object::Section(key, SectionRights::All)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().objects.insert(Shared::Section(key), name)?;
    Ok(handle)
}

/// 写像 `key` の新しいハンドルを権利 `rights` で作り、名前空間のハンドルの数を一つ増やす。
///
/// # 契約
/// - 前: `key` は名前空間に登録した写像 @caller
/// - 拒む: ハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: 新しいハンドル @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを入れた後で登録が無いと分かれば止まる
fn section_handle(ctx: &mut Ctx<'_, '_, Kernel32>, key: SectionKey, rights: SectionRights) -> Result<Handle, End> {
    let handle = ctx.parts().1.handles.insert(Object::Section(key, rights)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().objects.opened(Shared::Section(key))?;
    Ok(handle)
}

/// # 契約
/// - 拒む: 測っていない権利か継承する印、空の名前、`read_name` の拒む名前なら `End`
/// - 後: 名前が NULL なら ERROR_INVALID_PARAMETER、無ければ ERROR_FILE_NOT_FOUND、イベント・mutex・セマフォの名前なら ERROR_INVALID_HANDLE で NULL。写像なら権利 ([`open_rights`]) の新しいハンドルを返し、最後のエラーは変えない (guest/filemap.golden の named.open*・named.gone、guest/filemap2.golden の open.*・views_only.open・unmapped.open) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_file_mapping_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenFileMappingA";
    let Some(rights) = open_rights(access) else { return Err(unsupported(API, Kernel32Case::UnmeasuredRights)) };
    if inherit != 0 {
        return Err(unsupported(API, Kernel32Case::InheritedMapping));
    }
    match objects::read_name(ctx, API, name)? {
        Name::Null => ctx.fail(WinError::INVALID_PARAMETER, 0),
        Name::Empty => Err(unsupported(API, Kernel32Case::EmptyMappingName)),
        Name::Text(text) => match ctx.dll().objects.find(&text) {
            None => ctx.fail(WinError::FILE_NOT_FOUND, 0),
            Some(Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_)) => ctx.fail(WinError::INVALID_HANDLE, 0),
            Some(Shared::Section(key)) => Ok(Reply::Return(section_handle(ctx, key, rights)?.0)),
        },
    }
}

/// # 契約
/// - 拒む: [`map_view`] の拒むもの
/// - 後: 利用者の範囲の空きへの [`map_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`map_view`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn map_view_of_file(ctx: &mut Ctx<'_, '_, Kernel32>, (mapping, access, high, low, size): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    map_view(ctx, "MapViewOfFile", (mapping, access, high, low, size, 0))
}

/// # 契約
/// - 拒む: [`map_view`] の拒むもの
/// - 後: 先頭 `base` (0 は空きを探す) への [`map_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`map_view`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn map_view_of_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (mapping, access, high, low, size, base): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    map_view(ctx, "MapViewOfFileEx", (mapping, access, high, low, size, base))
}

/// 写像のハンドル `mapping` の見え方を置く (`base` が 0 なら空きを探す)。
///
/// # 契約
/// - 拒む: 疑似ハンドル、写像でない (NULL でない) ハンドル、測っていないアクセス・組・範囲、4 GiB を超える位置、利用者の範囲の外の先頭、見え方の置き方の失敗なら `End`
/// - 後: NULL のハンドルは ERROR_INVALID_HANDLE、[`allowed`] が拒めば ERROR_ACCESS_DENIED、[`span`] が拒めばそのエラー、先頭が 64 KiB に揃っていなければ ERROR_MAPPED_ALIGNMENT、置く所が空いていなければ ERROR_INVALID_ADDRESS で NULL。他は見え方を置いて先頭を返し、最後のエラーは変えない (guest/filemap.golden の view.*・placed.*) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見え方を置く途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn map_view(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (mapping, access, high, low, size, base): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    pseudo(api, mapping)?;
    if mapping == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let (key, rights) = match ctx.core().handles.get(Handle(mapping)) {
        Some(Object::Section(key, rights)) => (key, rights),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(_) | Object::Process(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Snapshot(_) | Object::Change(_)) | None => {
            return Err(unsupported(api, Kernel32Case::MapViewOfOtherHandle));
        }
    };
    let Some(kind) = view_kind(access) else { return Err(unsupported(api, Kernel32Case::UnmeasuredViewAccess)) };
    if high != 0 && allowed(ctx.dll().mappings.get(key).ok_or(state("ハンドルの写像が無い"))?.protect, rights, kind) == Allowed::Yes {
        return Err(unsupported(api, Kernel32Case::MappingOver4GiB));
    }
    match viewed(ctx, api, (key, rights, kind), (low, size, base))? {
        Ok(at) => Ok(Reply::Return(at)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// 写像 `key` の、`low` から `size` バイト (0 は終わりまで) の見え方を置く (`base` が 0 なら空きを探す)。
///
/// # 契約
/// - 拒む: 測っていない組と範囲、利用者の範囲の外の先頭、見え方の置き方の失敗なら `End`
/// - 後: 見え方の先頭か、[`allowed`]・[`span`]・先頭の揃い・空きで断る Windows のエラー。最後のエラーは変えない @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見え方を置く途中で止まる
///
/// 篩型で絞らない: 位置と大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (SectionKey, SectionRights, ViewKind), (u32, u32, u32)) -> Result<Result<u32, WinError>, End>)]
fn viewed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (key, rights, kind): (SectionKey, SectionRights, ViewKind), (low, size, base): (u32, u32, u32)) -> Result<Result<u32, WinError>, End> {
    let section = ctx.dll().mappings.get(key).ok_or(state("ハンドルの写像が無い"))?;
    match allowed(section.protect, rights, kind) {
        Allowed::Yes => {}
        Allowed::Denied => return Ok(Err(WinError::ACCESS_DENIED)),
        Allowed::Unmeasured => return Err(unsupported(api, Kernel32Case::UnmeasuredViewAccess)),
    }
    let (offset, len) = match span(section.len, low, size, section.file.is_some()) {
        Span::Valid(offset, len) => (offset, len),
        Span::Refused(error) => return Ok(Err(error)),
        Span::Unmeasured => return Err(unsupported(api, Kernel32Case::UnmeasuredViewSpan)),
    };
    if !base.is_multiple_of(VIEW_ALIGN) {
        return Ok(Err(MAPPED_ALIGNMENT));
    }
    needs::map_view(ctx, api, crate::win::kernel32::vm::View { section: key, offset, kind }, len, base)
}

/// ハンドル `mapping` の写像の、64 KiB の倍数の位置 `low` から `size` バイト (0 は終わりまで) を読むだけの見え方。windowscodecs の
/// WICCreateBitmapFromSection が使う。
///
/// # 契約
/// - 前: `low` は 64 KiB の倍数 @caller
/// - 拒む: 測っていない組と範囲、見え方の置き方の失敗なら `End`
/// - 後: 写像でないハンドルは INVALID_HANDLE、2 GiB 以上は INVALID_PARAMETER、写像の終わりから後は ACCESS_DENIED で断る。他は見え方の先頭 @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見え方を置く途中で止まる
///
/// 篩型で絞らない: 位置と大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub(in crate::win) fn read_only(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, mapping: u32, low: u32, size: u32) -> Result<Result<u32, WinError>, End> {
    let Some(Object::Section(key, rights)) = ctx.core().handles.get(Handle(mapping)) else { return Ok(Err(WinError::INVALID_HANDLE)) };
    if size > i32::MAX.unsigned_abs() {
        return Ok(Err(WinError::code::<87>()));
    }
    if low >= ctx.dll().mappings.get(key).ok_or(state("ハンドルの写像が無い"))?.len {
        return Ok(Err(WinError::ACCESS_DENIED));
    }
    viewed(ctx, api, (key, rights, ViewKind::Read), (low, size, 0))
}

/// # 契約
/// - 拒む: 見え方でない確保 (VirtualAlloc の領域と空きの他) の中のアドレス、外す途中の失敗なら `End`
/// - 後: 見え方の中のアドレスなら (途中でも) 見え方を全て外して TRUE で最後のエラーは変えない。他は ERROR_INVALID_ADDRESS で FALSE (guest/filemap.golden の unmap.*・closed.*) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外す途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn unmap_view_of_file(ctx: &mut Ctx<'_, '_, Kernel32>, (base,): (u32,)) -> Result<Reply, End> {
    match needs::unmap_view(ctx, base)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// 写像のハンドルを閉じた (CloseHandle) ことを数え、最後のハンドルなら名前を消す。見え方も無ければ写像の実体を放す。
///
/// # 契約
/// - 前: ハンドルは表から外した @caller
/// - 拒む: 登録が無いか、実体を放せなければ `End`
/// - 後: 名前空間のハンドルの数が一つ減る。最後のハンドルなら名前が消え、見え方も無ければ写像を表から外して実体の参照を放した (guest/filemap2.golden の views_only.*) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数えた後で実体を放す途中で止まる
pub(in crate::win) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, key: SectionKey) -> Result<(), End> {
    match ctx.dll_mut().objects.closed(Shared::Section(key))? {
        Closed::Open => Ok(()),
        Closed::Last => {
            if let Some((backing, holder)) = ctx.dll_mut().mappings.handles_closed(key)? {
                release(ctx.env(), backing, holder)?;
            }
            Ok(())
        }
    }
}

/// 使われなくなった写像の実体の参照を、持ち主のプロセスが生きていれば放す (終了したプロセスの参照は kome が放した)。
///
/// # 契約
/// - 拒む: kome が放すのを拒めば `End`
/// - 後: 持ち主が生きていれば実体の参照を放した @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 何も変えない
pub(in crate::win) fn release(env: &mut crate::win::Env<'_>, backing: BackingId, holder: ProcessId) -> Result<(), End> {
    if env.kernel.process_phase(holder) == Ok(kome::ProcessPhase::Alive) {
        env.kernel.release_backing(holder, backing)?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;

mod backed;
pub(in crate::win) use self::backed::{SectionReads, settled, written};
pub(in crate::win::kernel32) use self::backed::{Cut, USER_MAPPED_FILE, cut, follow_move, held, held_below};
use self::backed::create_backed;

#[cfg(test)]
mod tests {
    use super::*;

    /// guest/filemap.golden の create.* と guest/filemap2.golden の flags.* の指定。
    #[test]
    fn section_specs_match_the_golden() {
        assert_eq!(section_spec(0x04), SectionSpec::Valid(SectionProtect::ReadWrite, false));
        assert_eq!(section_spec(0x02), SectionSpec::Valid(SectionProtect::ReadOnly, false));
        assert_eq!(section_spec(0x08), SectionSpec::Valid(SectionProtect::WriteCopy, false));
        assert_eq!(section_spec(0x40), SectionSpec::Valid(SectionProtect::ExecuteReadWrite, false));
        assert_eq!(section_spec(0x20), SectionSpec::Valid(SectionProtect::ExecuteRead, false));
        assert_eq!(section_spec(0x04 | SEC_COMMIT), SectionSpec::Valid(SectionProtect::ReadWrite, false));
        assert_eq!(section_spec(0x04 | SEC_RESERVE), SectionSpec::Valid(SectionProtect::ReadWrite, true));
        assert_eq!(section_spec(0x02 | SEC_RESERVE), SectionSpec::Valid(SectionProtect::ReadOnly, true));
        assert_eq!(section_spec(0x01), SectionSpec::Refused(WinError::INVALID_PARAMETER));
        assert_eq!(section_spec(0), SectionSpec::Refused(WinError::INVALID_PARAMETER));
        assert_eq!(section_spec(0x04 | SEC_RESERVE | SEC_COMMIT), SectionSpec::Refused(WinError::INVALID_PARAMETER));
        assert_eq!(section_spec(0x04 | SEC_NOCACHE), SectionSpec::Refused(WinError::INVALID_PARAMETER));
        assert_eq!(section_spec(0x04 | PAGE_GUARD), SectionSpec::Refused(WinError::INVALID_PARAMETER));
        assert_eq!(section_spec(0x04 | SEC_IMAGE), SectionSpec::Refused(BAD_EXE_FORMAT));
        assert!(matches!(section_spec(0x80), SectionSpec::Unsupported(_)));
    }

    /// guest/filemap2.golden の rw.*・xrw.*・xr.*・wc.*・open.* の見え方。
    #[test]
    fn view_accesses_match_the_golden() {
        let kinds = [(0, ViewKind::NoAccess), (FILE_MAP_ALL_ACCESS, ViewKind::Write), (6, ViewKind::Write), (3, ViewKind::Write), (5, ViewKind::Read), (4, ViewKind::Read), (2, ViewKind::Write), (0x24, ViewKind::ExecuteRead), (0x22, ViewKind::ExecuteWrite), (1, ViewKind::Copy), (0x21, ViewKind::ExecuteCopy)];
        for (access, kind) in kinds {
            assert_eq!(view_kind(access), Some(kind), "{access:#x}");
        }
        let values: Vec<u32> = [ViewKind::NoAccess, ViewKind::Read, ViewKind::Write, ViewKind::Copy, ViewKind::ExecuteRead, ViewKind::ExecuteWrite, ViewKind::ExecuteCopy].map(ViewKind::value).to_vec();
        assert_eq!(values, [1, 2, 4, 8, 0x20, 0x40, 0x80]);
        assert_eq!(allowed(SectionProtect::ReadWrite, SectionRights::All, ViewKind::ExecuteRead), Allowed::Denied);
        assert_eq!(allowed(SectionProtect::ExecuteRead, SectionRights::All, ViewKind::Write), Allowed::Denied);
        assert_eq!(allowed(SectionProtect::WriteCopy, SectionRights::All, ViewKind::Write), Allowed::Denied);
        assert_eq!(allowed(SectionProtect::ReadOnly, SectionRights::All, ViewKind::Copy), Allowed::Yes);
        assert_eq!(allowed(SectionProtect::ReadWrite, SectionRights::Read, ViewKind::Write), Allowed::Denied);
        assert_eq!(allowed(SectionProtect::ReadWrite, SectionRights::Read, ViewKind::Copy), Allowed::Yes);
        assert_eq!(open_rights(FILE_MAP_COPY), Some(SectionRights::Read));
        assert_eq!(open_rights(FILE_MAP_ALL_ACCESS), Some(SectionRights::All));
    }

    /// guest/filemap.golden の view.offset*・view.too_long・view.odd_size と guest/filemap2.golden の odd.query の範囲。
    #[test]
    fn view_spans_match_the_golden() {
        assert_eq!(span(0x21000, 0, 0, false), Span::Valid(0, 0x21000));
        assert_eq!(span(0x21000, 0x10000, 0, false), Span::Valid(0x10000, 0x11000));
        assert_eq!(span(0x21000, 0x20000, 0, false), Span::Valid(0x20000, 0x1000));
        assert_eq!(span(0x21000, 0x1000, 0, false), Span::Refused(MAPPED_ALIGNMENT));
        assert_eq!(span(0x21000, 0x30000, 0, false), Span::Refused(WinError::ACCESS_DENIED));
        assert_eq!(span(0x21000, 0, 0x22000, false), Span::Refused(WinError::ACCESS_DENIED));
        assert_eq!(span(0x21000, 0, 0x1234, false), Span::Valid(0, 0x2000));
        assert_eq!(span(0x1001, 0, 0, false), Span::Valid(0, 0x2000));
        assert_eq!(span(0x12345, 0x10000, 0x2345, true), Span::Valid(0x10000, 0x3000));
        assert_eq!(span(0x12345, 0x10000, 0x2346, true), Span::Refused(WinError::ACCESS_DENIED));
    }
}
