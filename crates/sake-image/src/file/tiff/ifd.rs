//! ページの目録 (IFD) の読み取り。

use crate::file::Unread;

/// 読むページの数の上限。
const PAGES: usize = 256;
/// 目録の一つの長さ。
const ENTRY: usize = 12;
/// ICC プロファイルの札と、Exif の目録を指す札。一つのページに二つあるときは測っていない。
const ICC_PROFILE: u16 = 34675;
const EXIF_IFD: u16 = 34665;

/// 絵の読み方に使う札。
const READ: [u16; 31] = [254, 255, 256, 257, 258, 259, 262, 266, 270, 271, 272, 273, 274, 277, 278, 279, 282, 283, 284, 296, 305, 306, 315, 317, 320, 322, 323, 324, 325, 338, 339];
/// 絵の読み方を変えないと測った札 (色のコンテキストの札を含む)。ほかの札のあるページは、読み方が変わるか測っていない。
const CARRIED: [u16; 42] = [263, 264, 265, 269, 280, 281, 285, 286, 287, 288, 289, 290, 291, 292, 297, 301, 318, 319, 330, 332, 337, 340, 341, 529, 531, 532, 700, 33432, 33550, 33723, 33922, 34377, ICC_PROFILE, EXIF_IFD, 34735, 34853, 37724, 42112, 50000, 50341, 50706, 65000];

/// 数の並び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    /// 小さい桁から ("II")。
    Little,
    /// 大きい桁から ("MM")。
    Big,
}

impl Order {
    /// `at` からの 16 ビット。
    ///
    /// # 契約
    /// - 拒む: 足りなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 並び方に合わせた数 @test(tiff_pages_are_decoded)
    fn half(self, data: &[u8], at: usize) -> Result<u16, Unread> {
        let bytes = *data.get(at..).and_then(<[u8]>::first_chunk).ok_or(Unread::Unmeasured)?;
        Ok(match self {
            Order::Little => u16::from_le_bytes(bytes),
            Order::Big => u16::from_be_bytes(bytes),
        })
    }

    /// `at` からの 32 ビット。
    ///
    /// # 契約
    /// - 拒む: 足りなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 並び方に合わせた数 @test(tiff_pages_are_decoded)
    fn word(self, data: &[u8], at: usize) -> Result<u32, Unread> {
        let bytes = *data.get(at..).and_then(<[u8]>::first_chunk).ok_or(Unread::Unmeasured)?;
        Ok(match self {
            Order::Little => u32::from_le_bytes(bytes),
            Order::Big => u32::from_be_bytes(bytes),
        })
    }
}

/// 札の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Value {
    /// 16 ビットか 32 ビットの整数の並び。
    Numbers(Vec<u32>),
    /// 分子と分母の並び。
    Ratios(Vec<[u32; 2]>),
    /// ほかの種類。
    Other,
}

/// 一つのページ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Page {
    /// 目録のある位置。
    pub(super) at: usize,
    /// 数の並び方。
    pub(super) order: Order,
    /// 札と値。
    entries: Vec<(u16, Value)>,
}

impl Page {
    /// 札 `tag` の値。
    ///
    /// # 契約
    /// - 後: 札が無ければ `None` @test(tiff_pages_are_decoded)
    fn value(&self, tag: u16) -> Option<&Value> {
        self.entries.iter().find(|(held, _)| *held == tag).map(|(_, value)| value)
    }

    /// 札 `tag` の整数の並び。
    ///
    /// # 契約
    /// - 拒む: 整数でなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 札が無ければ `None` @test(tiff_pages_are_decoded)
    pub(super) fn numbers(&self, tag: u16) -> Result<Option<&[u32]>, Unread> {
        match self.value(tag) {
            None => Ok(None),
            Some(Value::Numbers(numbers)) => Ok(Some(numbers)),
            Some(Value::Ratios(_) | Value::Other) => Err(Unread::Unmeasured),
        }
    }

    /// 札 `tag` の一つだけの整数。札が無ければ `default`。
    ///
    /// # 契約
    /// - 拒む: 一つの整数でなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 値か `default` @test(tiff_pages_are_decoded)
    pub(super) fn single(&self, tag: u16, default: Option<u32>) -> Result<u32, Unread> {
        match self.numbers(tag)? {
            Some(&[number]) => Ok(number),
            Some(_) => Err(Unread::Unmeasured),
            None => default.ok_or(Unread::Unmeasured),
        }
    }

    /// 札 `tag` の分数。
    ///
    /// # 契約
    /// - 拒む: 一つの分数でなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 札が無ければ `None` @test(tiff_pages_are_decoded)
    pub(super) fn ratio(&self, tag: u16) -> Result<Option<[u32; 2]>, Unread> {
        match self.value(tag) {
            None => Ok(None),
            Some(Value::Ratios(ratios)) => ratios.first().copied().map(Some).ok_or(Unread::Unmeasured),
            Some(Value::Numbers(_) | Value::Other) => Err(Unread::Unmeasured),
        }
    }
}

/// ページの目録を順にたどる。
///
/// # 契約
/// - 拒む: 目録がファイルに収まらないか、ページが無いか多すぎるか、知らない札があれば `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: ページの順の目録 @test(tiff_pages_are_decoded)
pub(super) fn pages(data: &[u8]) -> Result<Vec<Page>, Unread> {
    let order = if data.starts_with(b"II") { Order::Little } else { Order::Big };
    let mut pages = Vec::new();
    let mut next = order.word(data, 4)?;
    while next != 0 {
        if pages.len() >= PAGES {
            return Err(Unread::Unmeasured);
        }
        let at = usize::try_from(next).map_err(|_| Unread::Unmeasured)?;
        let count = usize::from(order.half(data, at)?);
        let first = at.saturating_add(2);
        let end = first.saturating_add(count.saturating_mul(ENTRY));
        let entries = data.get(first..end).ok_or(Unread::Unmeasured)?.as_chunks::<ENTRY>().0.iter().map(|entry| entry_of(data, order, entry)).collect::<Result<Vec<_>, _>>()?;
        if repeated(&entries, ICC_PROFILE) || repeated(&entries, EXIF_IFD) {
            return Err(Unread::Unmeasured);
        }
        pages.push(Page { at, order, entries });
        next = order.word(data, end)?;
    }
    if pages.is_empty() {
        return Err(Unread::Unmeasured);
    }
    Ok(pages)
}

/// 札 `one` が二つ以上あるか。
///
/// # 契約
/// - 後: 二つ目があれば真 @test(a_repeated_color_tag_is_not_read)
fn repeated(entries: &[(u16, Value)], one: u16) -> bool {
    let mut held = false;
    for (tag, _) in entries {
        if *tag == one {
            if held {
                return true;
            }
            held = true;
        }
    }
    false
}

/// 目録の一つ。
///
/// # 契約
/// - 拒む: 知らない札か、値がファイルに収まらなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 札と値 @test(tiff_pages_are_decoded)
fn entry_of(data: &[u8], order: Order, entry: &[u8; ENTRY]) -> Result<(u16, Value), Unread> {
    let tag = order.half(entry, 0)?;
    if !READ.contains(&tag) && !CARRIED.contains(&tag) {
        return Err(Unread::Unmeasured);
    }
    let kind = order.half(entry, 2)?;
    let count = usize::try_from(order.word(entry, 4)?).map_err(|_| Unread::Unmeasured)?;
    let width = match kind {
        7 => 1,
        3 => 2,
        4 => 4,
        5 => 8,
        _ => return Ok((tag, Value::Other)),
    };
    let length = count.checked_mul(width).ok_or(Unread::Unmeasured)?;
    let bytes = if length <= 4 {
        entry.get(8..)
    } else {
        let at = usize::try_from(order.word(entry, 8)?).map_err(|_| Unread::Unmeasured)?;
        data.get(at..)
    };
    let bytes = bytes.and_then(|bytes| bytes.get(..length)).ok_or(Unread::Unmeasured)?;
    if kind == 7 {
        return Ok((tag, Value::Other));
    }
    let each = (0..count).map(|index| index.saturating_mul(width));
    let value = match kind {
        3 => Value::Numbers(each.map(|at| order.half(bytes, at).map(u32::from)).collect::<Result<_, _>>()?),
        4 => Value::Numbers(each.map(|at| order.word(bytes, at)).collect::<Result<_, _>>()?),
        _ => Value::Ratios(each.map(|at| Ok([order.word(bytes, at)?, order.word(bytes, at.saturating_add(4))?])).collect::<Result<_, Unread>>()?),
    };
    Ok((tag, value))
}
