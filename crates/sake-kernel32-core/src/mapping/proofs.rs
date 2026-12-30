//! 写像の指定の解釈 (`section_spec`・`view_kind`・`open_rights`・`allowed`・`span`) の、全ての 32 ビットの値についての
//! 性質。Windows 実機との照合は guest/filemap.c・guest/filemap2.c の縦断試験。

use sake_winapi::error::WinError;

use super::rules::{Allowed, SectionSpec, allowed, open_rights, section_spec, view_kind};
use super::span::{Backing, Cut, Extent, Span, Truncation, Window, cut, extent, span};
use sake_geom::Span as Range;
use crate::memory::pages::PAGE;
use crate::handles::SectionRights;
use crate::sync::{SectionProtect, ViewKind};

/// 扱える保護の指定は下の 8 ビットが五つの権限で上が 0・SEC_COMMIT・SEC_RESERVE だけで、PAGE_NOACCESS と 0 は
/// INVALID_PARAMETER (guest/filemap.golden の create.noaccess・create.zero_protect)。
#[kani::proof]
#[kani::unwind(6)]
fn section_specs_follow_the_measured_table() {
    let value: u32 = kani::any();
    match section_spec(value) {
        SectionSpec::Valid(_, reserve) => {
            assert!([0x02, 0x04, 0x08, 0x20, 0x40].contains(&(value & 0xFF)));
            assert!([0, 0x800_0000, 0x400_0000].contains(&(value & !0xFF)));
            assert_eq!(reserve, value & !0xFF == 0x400_0000);
        }
        SectionSpec::Refused(error) => assert!(error == WinError::INVALID_PARAMETER || (error == WinError::code::<193>() && value == 0x100_0004)),
        SectionSpec::Unsupported(_) => assert!(value & 0xFF > 1 || value & !0xFF != 0),
    }
    assert_eq!(section_spec(0x01), SectionSpec::Refused(WinError::INVALID_PARAMETER));
    assert_eq!(section_spec(0x0C00_0004), SectionSpec::Refused(WinError::INVALID_PARAMETER));
}

/// 求める見え方は、書く・実行するビットに従い、ALL_ACCESS は読み書き。写像とハンドルが許す見え方の権限は
/// 写像の権限を越えない。見え方の `PAGE_*` と kome の権限は一対一。
#[kani::proof]
#[kani::unwind(2)]
fn view_accesses_follow_the_measured_table() {
    let access: u32 = kani::any();
    if let Some(kind) = view_kind(access) {
        let write = matches!(kind, ViewKind::Write | ViewKind::ExecuteWrite);
        assert!(access == 0xF_001F || write == (access & 0x2 != 0));
        assert_eq!(kind.prot().allows(kome::Access::Write), write);
        assert_eq!(kind.prot().is_copy_on_write(), matches!(kind, ViewKind::Copy | ViewKind::ExecuteCopy));
        let section: SectionProtect = match kani::any::<u8>() % 5 {
            0 => SectionProtect::ReadOnly,
            1 => SectionProtect::ReadWrite,
            2 => SectionProtect::WriteCopy,
            3 => SectionProtect::ExecuteRead,
            _ => SectionProtect::ExecuteReadWrite,
        };
        let rights = match kani::any::<u8>() % 4 {
            0 => SectionRights::All,
            1 => SectionRights::Read,
            2 => SectionRights::Write,
            _ => SectionRights::ReadWrite,
        };
        if allowed(section, rights, kind) == Allowed::Yes {
            assert!(!write || matches!(section, SectionProtect::ReadWrite | SectionProtect::ExecuteReadWrite));
            assert!(!kind.prot().allows(kome::Access::Execute) || matches!(section, SectionProtect::ExecuteRead | SectionProtect::ExecuteReadWrite));
            assert!(!write || rights != SectionRights::Read);
            assert!(write || rights != SectionRights::Write);
        }
        assert_eq!(kind.value().count_ones(), 1);
    }
    if let Some(rights) = open_rights(access) {
        assert_eq!(rights == SectionRights::All, access == 0xF_001F);
        assert_eq!(rights == SectionRights::Write, access == 0x2);
        assert_eq!(rights == SectionRights::ReadWrite, access == 0x6);
    }
}

/// 置ける見え方は写像の中に収まり、位置は 64 KiB、長さはページの倍数。
#[kani::proof]
#[kani::unwind(2)]
fn view_spans_follow_the_measured_table() {
    let len: u32 = kani::any();
    let offset: u32 = kani::any();
    let size: u32 = kani::any();
    kani::assume(len != 0);
    let exact: bool = kani::any();
    match span(Window { len, range: Range { start: offset, len: size }, exact }) {
        Span::Valid(at, view) => {
            assert_eq!(at, offset);
            assert_eq!(at % 0x1_0000, 0);
            assert!(view != 0 && view % PAGE == 0);
            assert!(!exact || size == 0 || u64::from(offset) + u64::from(size) <= u64::from(len));
            assert!(u64::from(at) + u64::from(view) <= (u64::from(len) + u64::from(PAGE) - 1) / u64::from(PAGE) * u64::from(PAGE));
        }
        Span::Refused(error) => assert!(error == WinError::code::<1132>() || error == WinError::ACCESS_DENIED),
        Span::Unmeasured => {}
    }
}

/// 決まった大きさは 0 でなくファイルの中に収まり、指定があれば指定どおり。
#[kani::proof]
#[kani::unwind(1)]
fn backed_extents_stay_inside_the_file() {
    let (file, asked): (u64, u64) = (kani::any(), kani::any());
    match extent(Backing { file, asked }) {
        Extent::Valid(len) => {
            let len = u64::from(len);
            assert!(len != 0 && len <= file && (asked == 0 || asked == len) && (asked != 0 || file == len));
        }
        Extent::Refused(_) => assert!(asked > file || (file == 0 && asked == 0)),
        Extent::Unsupported(_) => assert!(asked <= file && file >= 1 << 32),
    }
}

/// 写像の見せる所を失う切り詰めは必ず拒み、縮めない変更は必ず許す。
#[kani::proof]
#[kani::unwind(1)]
fn mapped_files_are_not_cut() {
    let (held, file, len): (Option<u32>, u64, u64) = (kani::any(), kani::any(), kani::any());
    match cut(Truncation { held, file, len }) {
        Cut::Free => assert!(held.is_none() || len >= file),
        Cut::Refused => assert!(len < file && held.is_some_and(|held| len < u64::from(held))),
        Cut::Unmeasured => assert!(len < file && held.is_some_and(|held| len >= u64::from(held))),
    }
}
