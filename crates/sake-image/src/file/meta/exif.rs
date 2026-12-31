//! JPEG の Exif の塊: TIFF の IFD を、Windows の読み手の並べる名前と値にする。
//!
//! 型ごとの値は Windows 実機 (guest/wicexif.golden) で測った。測っていない作り (小さい絵の IFD、特別な中身の番号、番号の順でない
//! 項目、壊れた位置) を持つ塊は、塊の全体を [`Entry::Unmeasured`] にする。

use std::rc::Rc;

use super::{Block, Entry, Item, Kind, Name, Scalar, Value};

mod fields;

/// Exif の IFD を指す番号。
pub(super) const EXIF: u16 = 0x8769;
/// GPS の IFD を指す番号。
pub(super) const GPS: u16 = 0x8825;

/// 測っていない作り。
struct Unknown;

/// TIFF の中身と、数の並び。
#[derive(Clone, Copy)]
struct Tiff<'data> {
    data: &'data [u8],
    little: bool,
}

/// `Exif` と 0 の二つの後の TIFF の塊。
///
/// # 契約
/// - 拒む: 測っていない作りは [`Entry::Unmeasured`] @test(a_thumbnail_or_a_broken_offset_is_unmeasured)
/// - 後: 名前の無い番号 0 に IFD を持つ app1 の塊 @test(blocks_match_windows)
pub(super) fn block(tiff: &[u8]) -> Entry {
    match opened(tiff) {
        Ok(image) => block_of(Kind::App1, vec![Item { name: Name::Number(0), value: Value::Block(image) }]),
        Err(Unknown) => Entry::Unmeasured,
    }
}

fn block_of(kind: Kind, items: Vec<Item>) -> Entry {
    Entry::Block(Rc::new(Block { kind, items, broken: false, unread: None }))
}

/// 初めの IFD。
fn opened(data: &[u8]) -> Result<Rc<Block>, Unknown> {
    let little = match data.first_chunk::<2>() {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(Unknown),
    };
    let tiff = Tiff { data, little };
    if tiff.short(2)? != 42 {
        return Err(Unknown);
    }
    directory(tiff, tiff.long(4)?, Kind::Ifd)
}

/// 位置 `at` の種類 `kind` の IFD。
fn directory(tiff: Tiff<'_>, at: u32, kind: Kind) -> Result<Rc<Block>, Unknown> {
    let at = usize::try_from(at).map_err(|_| Unknown)?;
    let count = usize::from(tiff.short(at)?);
    let mut items = Vec::new();
    let mut before = None;
    for index in 0..count {
        let entry = at.saturating_add(2).saturating_add(index.saturating_mul(12));
        let tag = tiff.short(entry)?;
        if before.is_some_and(|before| before >= tag) {
            return Err(Unknown);
        }
        before = Some(tag);
        let value = match (kind, tag) {
            (Kind::Ifd, EXIF) => Value::Block(directory(tiff, pointed(tiff, entry)?, Kind::Exif)?),
            (Kind::Ifd, GPS) => Value::Block(directory(tiff, pointed(tiff, entry)?, Kind::Gps)?),
            _ => fields::value(tiff, entry, tag)?,
        };
        items.push(Item { name: Name::Number(tag), value });
    }
    // 次の IFD (小さい絵) の読み方は測っていない。
    if tiff.long(at.saturating_add(2).saturating_add(count.saturating_mul(12)))? != 0 {
        return Err(Unknown);
    }
    Ok(Rc::new(Block { kind, items, broken: false, unread: None }))
}

/// IFD を指す項目の位置。LONG が一つのもの。
fn pointed(tiff: Tiff<'_>, entry: usize) -> Result<u32, Unknown> {
    if tiff.short(entry.saturating_add(2))? != 4 || tiff.long(entry.saturating_add(4))? != 1 {
        return Err(Unknown);
    }
    tiff.long(entry.saturating_add(8))
}

impl<'data> Tiff<'data> {
    fn bytes(self, at: usize, len: usize) -> Result<&'data [u8], Unknown> {
        self.data.get(at..).and_then(|rest| rest.get(..len)).ok_or(Unknown)
    }

    fn short(self, at: usize) -> Result<u16, Unknown> {
        let &[a, b] = self.bytes(at, 2)? else { return Err(Unknown) };
        Ok(if self.little { u16::from_le_bytes([a, b]) } else { u16::from_be_bytes([a, b]) })
    }

    fn long(self, at: usize) -> Result<u32, Unknown> {
        let &[a, b, c, d] = self.bytes(at, 4)? else { return Err(Unknown) };
        Ok(if self.little { u32::from_le_bytes([a, b, c, d]) } else { u32::from_be_bytes([a, b, c, d]) })
    }
}
