//! PNG。libpng の png_read_info と同じく、初めの IDAT の見出しまでを読む。画素 (IDAT の中身) は見ない。

use super::{FileFormat, Info, array, format};

/// libpng が受ける幅と高さの上限。
const LIMIT: u32 = 1_000_000;

/// PNG の塊の CRC。
///
/// # 契約
/// - 後: ISO 3309 の CRC-32 @test(crc_of_iend)
///
/// 篩型で絞らない: どのバイト列でも
pub(super) fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| crc.unbounded_shr(1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()))
    })
}

/// 塊の種類・中身・CRC が合うかと、次の塊の位置。中身か CRC が欠ければ `None`。
fn chunk(data: &[u8], at: usize) -> Option<([u8; 4], &[u8], bool, usize)> {
    let length = usize::try_from(u32::from_be_bytes(array(data, at)?)).ok()?;
    let kind = array(data, at.checked_add(4)?)?;
    let body = at.checked_add(8)?;
    let end = body.checked_add(length)?;
    let sum = u32::from_be_bytes(array(data, end)?);
    let checked = data.get(at.checked_add(4)?..end)?;
    Some((kind, data.get(body..end)?, crc(checked) == sum, end.checked_add(4)?))
}

/// PNG。
///
/// # 契約
/// - 拒む: IHDR が無いか値がおかしい、IDAT の見出しの前に IEND・知らない大事な塊・壊れた PLTE がある、パレットの形式に PLTE が無ければ `None`
/// - 後: 色の種類・深さ・tRNS で決まる形式 @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn read(data: &[u8]) -> Option<Info> {
    let (kind, head, sound, mut at) = chunk(data, 8)?;
    let &[w0, w1, w2, w3, h0, h1, h2, h3, depth, color, compression, filter, interlace] = head else { return None };
    let (width, height) = (u32::from_be_bytes([w0, w1, w2, w3]), u32::from_be_bytes([h0, h1, h2, h3]));
    let depths: &[u8] = match color {
        0 => &[1, 2, 4, 8, 16],
        3 => &[1, 2, 4, 8],
        2 | 4 | 6 => &[8, 16],
        _ => return None,
    };
    let sides = 1..=LIMIT;
    if kind != *b"IHDR" || !sound || !depths.contains(&depth) || !sides.contains(&width) || !sides.contains(&height) {
        return None;
    }
    if compression != 0 || filter != 0 || interlace > 1 {
        return None;
    }
    let (mut palette, mut transparent) = (false, false);
    loop {
        let next = array::<4>(data, at.checked_add(4)?)?;
        if next == *b"IDAT" {
            break;
        }
        let (kind, body, sound, after) = chunk(data, at)?;
        match &kind {
            b"PLTE" if sound => palette = true,
            b"tRNS" => {
                let fits = match color {
                    0 => body.len() == 2,
                    2 => body.len() == 6,
                    3 => palette,
                    _ => false,
                };
                transparent = transparent || (sound && fits);
            }
            // 大文字で始まる塊は読み飛ばせない。
            [first, ..] if first.is_ascii_uppercase() => return None,
            _ => {}
        }
        at = after;
    }
    if color == 3 && !palette {
        return None;
    }
    let deep = depth == 16;
    let found = match color {
        0 if transparent => format::A8L8,
        0 if deep => format::L16,
        0 => format::L8,
        2 | 6 if deep => format::A16B16G16R16,
        2 if transparent => format::A8R8G8B8,
        2 => format::X8R8G8B8,
        3 => format::P8,
        4 => format::A8L8,
        _ => format::A8R8G8B8,
    };
    Some(Info::flat(width, height, found, FileFormat::Png))
}
