use sake_winapi::error::WinError;

use super::rules::*;
use sake_geom::Span as Range;

use super::span::*;
use crate::handles::SectionRights;
use crate::sync::{SectionProtect, ViewKind};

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
    let refused = |error| Span::Refused(error);
    let cases = [
        (0x21000, 0, 0, false, Span::Valid(0, 0x21000)),
        (0x21000, 0x10000, 0, false, Span::Valid(0x10000, 0x11000)),
        (0x21000, 0x20000, 0, false, Span::Valid(0x20000, 0x1000)),
        (0x21000, 0x1000, 0, false, refused(MAPPED_ALIGNMENT)),
        (0x21000, 0x30000, 0, false, refused(WinError::ACCESS_DENIED)),
        (0x21000, 0, 0x22000, false, refused(WinError::ACCESS_DENIED)),
        (0x21000, 0, 0x1234, false, Span::Valid(0, 0x2000)),
        (0x1001, 0, 0, false, Span::Valid(0, 0x2000)),
        (0x12345, 0x10000, 0x2345, true, Span::Valid(0x10000, 0x3000)),
        (0x12345, 0x10000, 0x2346, true, refused(WinError::ACCESS_DENIED)),
    ];
    for (len, start, size, exact, expected) in cases {
        assert_eq!(span(Window { len, range: Range { start, len: size }, exact }), expected, "{len:#x} {start:#x} {size:#x}");
    }
}
