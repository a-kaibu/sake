//! JPEG の Exif の塊: TIFF の IFD を、Windows の読み手の並べる名前と値にする。
//!
//! 型ごとの値は Windows 実機 (guest/wicexif.golden・guest/wicexthumb.golden) で測った。測っていない作り (特別な中身の番号、壊れた位置、初めと縮小した絵のほかの IFD) を持つ塊は、塊の全体を [`Entry::Unmeasured`] にする。

use std::rc::Rc;

use super::{Block, Entry, Item, Kind, Name, Scalar, Value};

mod fields;

/// Exif の IFD を指す番号。
pub(super) const EXIF: u16 = 0x8769;
/// GPS の IFD を指す番号。
pub(super) const GPS: u16 = 0x8825;
/// Exif の IFD の中の、相互運用の IFD を指す番号。
pub(super) const INTEROP: u16 = 0xa005;
/// app1 の塊の中の、縮小した絵の IFD の番号。
pub(super) const THUMB: u16 = 1;

/// 縮小した絵の中身の位置と長さの番号。
const DATA_AT: u16 = 0x0201;
const DATA_LEN: u16 = 0x0202;
/// 圧縮の番号と、JPEG の値。
const COMPRESSION: u16 = 0x0103;
const JPEG: u64 = 6;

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
/// - 拒む: 測っていない作りは [`Entry::Unmeasured`] @test(a_broken_offset_is_unmeasured)
/// - 後: 名前の無い番号 0 に IFD、次の IFD があれば番号 1 に縮小した絵の IFD を持つ app1 の塊 @test(blocks_match_windows) @test(thumbnails_are_read) @test(entries_are_listed_by_number_without_repeats)
pub(super) fn block(tiff: &[u8]) -> Entry {
    match opened(tiff) {
        Ok((image, thumb)) => {
            let mut items = vec![Item { name: Name::Number(0), value: Value::Block(image) }];
            items.extend(thumb.map(|thumb| Item { name: Name::Number(THUMB), value: Value::Block(thumb) }));
            block_of(Kind::App1, items)
        }
        Err(Unknown) => Entry::Unmeasured,
    }
}

fn block_of(kind: Kind, items: Vec<Item>) -> Entry {
    Entry::Block(Rc::new(Block { kind, items, broken: false, unread: None }))
}

/// 初めの IFD と、その次の IFD。
fn opened(data: &[u8]) -> Result<(Rc<Block>, Option<Rc<Block>>), Unknown> {
    let little = match data.first_chunk::<2>() {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(Unknown),
    };
    let tiff = Tiff { data, little };
    if tiff.short(2)? != 42 {
        return Err(Unknown);
    }
    let (image, next) = directory(tiff, tiff.long(4)?, Kind::Ifd)?;
    if next == 0 {
        return Ok((image, None));
    }
    // 縮小した絵の IFD の次は、Windows の読み手は読まない。
    let (thumb, _) = directory(tiff, next, Kind::Thumb)?;
    Ok((image, Some(thumb)))
}

/// 位置 `at` の種類 `kind` の IFD と、次の IFD の位置。
fn directory(tiff: Tiff<'_>, at: u32, kind: Kind) -> Result<(Rc<Block>, u32), Unknown> {
    let at = usize::try_from(at).map_err(|_| Unknown)?;
    let count = usize::from(tiff.short(at)?);
    let mut entries = Vec::new();
    for index in 0..count {
        let entry = at.saturating_add(2).saturating_add(index.saturating_mul(12));
        let tag = tiff.short(entry)?;
        let value = match (kind, tag) {
            (Kind::Ifd, EXIF) => Value::Block(inner(tiff, entry, Kind::Exif)?),
            (Kind::Ifd, GPS) => Value::Block(inner(tiff, entry, Kind::Gps)?),
            (Kind::Exif, INTEROP) => Value::Block(inner(tiff, entry, Kind::Interop)?),
            (Kind::Thumb, EXIF | GPS) => return Err(Unknown),
            _ => fields::value(tiff, entry, tag)?,
        };
        entries.push((tag, value));
    }
    // Windows は番号の順に並べ、同じ番号は初めの項目だけを持つ。
    entries.sort_by_key(|&(tag, _)| tag);
    entries.dedup_by_key(|&mut (tag, _)| tag);
    let mut items: Vec<Item> = entries.into_iter().map(|(tag, value)| Item { name: Name::Number(tag), value }).collect();
    if kind == Kind::Thumb {
        items.splice(0..0, pictured(tiff, &items)?);
    }
    let next = tiff.long(at.saturating_add(2).saturating_add(count.saturating_mul(12)))?;
    // 初めの IFD のほかの次の IFD の読み方は測っていない。
    if next != 0 && !matches!(kind, Kind::Ifd | Kind::Thumb) {
        return Err(Unknown);
    }
    Ok((Rc::new(Block { kind, items, broken: false, unread: None }), next))
}

/// 項目 `entry` が指す種類 `kind` の IFD。
fn inner(tiff: Tiff<'_>, entry: usize, kind: Kind) -> Result<Rc<Block>, Unknown> {
    Ok(directory(tiff, pointed(tiff, entry)?, kind)?.0)
}

/// 縮小した絵の中身の、名前の無い値。位置と長さの項目があるときだけ。
fn pictured(tiff: Tiff<'_>, items: &[Item]) -> Result<Option<Item>, Unknown> {
    let number = |tag| items.iter().find_map(|item| match (&item.name, &item.value) {
        (Name::Number(name), Value::Number(_, value)) if *name == tag => Some(*value),
        _ => None,
    });
    match (number(DATA_AT), number(DATA_LEN)) {
        (None, None) => Ok(None),
        (Some(at), Some(len)) if number(COMPRESSION) == Some(JPEG) => {
            let at = usize::try_from(at).map_err(|_| Unknown)?;
            let len = usize::try_from(len).map_err(|_| Unknown)?;
            Ok(Some(Item { name: Name::Nothing, value: Value::Blob(tiff.bytes(at, len)?.to_vec()) }))
        }
        _ => Err(Unknown),
    }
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
