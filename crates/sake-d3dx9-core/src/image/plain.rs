//! 見出しの素朴な形式: PPM・PFM・Radiance HDR と、名乗りの無い TGA。

use sake_num::{Absent, OrAbsent};

use super::{FileFormat, Info, array, format};

/// 空白とコメントで区切った字の列を読む。
struct Words<'a> {
    rest: &'a [u8],
}

impl<'a> Words<'a> {
    /// 次の語と、その直後の区切りの一字を除いた残り。
    fn next(&mut self) -> Option<&'a [u8]> {
        while let Some((&first, tail)) = self.rest.split_first() {
            if first == b'#' {
                let line = tail.iter().position(|byte| *byte == b'\n')?;
                self.rest = tail.get(line..)?;
            } else if first.is_ascii_whitespace() {
                self.rest = tail;
            } else {
                break;
            }
        }
        let end = self.rest.iter().position(u8::is_ascii_whitespace).absent(Absent::NotFound, self.rest.len());
        let (word, tail) = self.rest.split_at_checked(end)?;
        // 区切りの CR LF は一つと数える。
        let skip = if tail.starts_with(b"\r\n") { 2 } else { tail.len().min(1) };
        self.rest = tail.get(skip..)?;
        (!word.is_empty()).then_some(word)
    }

    fn number(&mut self) -> Option<u32> {
        number(self.next()?)
    }
}

/// 10 進の数。
fn number(word: &[u8]) -> Option<u32> {
    word.iter().try_fold(0u32, |value, byte| {
        let digit = char::from(*byte).to_digit(10)?;
        value.checked_mul(10)?.checked_add(digit)
    })
}

/// PPM (P3 と P6)。最大の値は 255 以下。
///
/// P6 の画素は 3 バイトずつ読み、画素の境目でデータが尽きれば失敗するが、画素の途中で尽きても成功する (d3dx の読み方)。
///
/// # 契約
/// - 拒む: 見出しの数が読めない、幅か高さが 0、最大の値が 255 を超える、画素が足りなければ `None`
/// - 後: X8R8G8B8 @test(sake::guests d3dximage::the_default_host_matches_windows) @test(ppm_stops_only_between_pixels)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn ppm(data: &[u8]) -> Option<Info> {
    let mut words = Words { rest: data };
    let text = words.next()? == b"P3";
    let (width, height, largest) = (words.number()?, words.number()?, words.number()?);
    if width == 0 || height == 0 || largest > 255 {
        return None;
    }
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    if text {
        for _ in 0..pixels.saturating_mul(3) {
            words.number()?;
        }
    } else {
        let held = u64::try_from(words.rest.len()).ok()?;
        if held < pixels.saturating_mul(3) && held.rem_euclid(3) == 0 {
            return None;
        }
    }
    Some(Info::flat(width, height, format::X8R8G8B8, FileFormat::Ppm))
}

/// `\n` で終わる一行と残り。
fn line(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = data.iter().position(|byte| *byte == b'\n')?;
    Some((data.get(..end)?, data.get(end.checked_add(1)?..)?))
}

/// 空白で区切った初めの語と残り。
fn spaced(mut text: &[u8]) -> Option<(&[u8], &[u8])> {
    while let Some((&b' ', tail)) = text.split_first() {
        text = tail;
    }
    let end = text.iter().position(|byte| *byte == b' ').absent(Absent::NotFound, text.len());
    let (word, tail) = text.split_at_checked(end)?;
    (!word.is_empty()).then_some((word, tail))
}

/// 空白で区切った二つの数。
fn pair(text: &[u8]) -> Option<(u32, u32)> {
    let (first, rest) = spaced(text)?;
    let (second, _) = spaced(rest)?;
    Some((number(first)?, number(second)?))
}

/// PFM。見出しの区切りは `\n` だけ。色も灰色も A32B32G32R32F。
///
/// # 契約
/// - 拒む: 3 行の見出しが読めないか、画素が足りなければ `None`
/// - 後: A32B32G32R32F @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn pfm(data: &[u8]) -> Option<Info> {
    let (kind, rest) = line(data)?;
    let channels = match kind {
        b"PF" => 12u64,
        b"Pf" => 4,
        _ => return None,
    };
    let (size, rest) = line(rest)?;
    let (width, height) = pair(size)?;
    let (scale, rest) = line(rest)?;
    if scale.ends_with(b"\r") {
        return None;
    }
    let need = u64::from(width).saturating_mul(u64::from(height)).saturating_mul(channels);
    (need <= u64::try_from(rest.len()).ok()?).then_some(Info::flat(width, height, format::A32B32G32R32F, FileFormat::Pfm))
}

/// `-Y 高さ +X 幅` か `+X 幅 -Y 高さ` の形の行。
fn resolution(text: &[u8]) -> Option<(u32, u32)> {
    let (first, rest) = spaced(text)?;
    let (one, rest) = spaced(rest)?;
    let (second, rest) = spaced(rest)?;
    let (two, _) = spaced(rest)?;
    let (one, two) = (number(one)?, number(two)?);
    match (first, second) {
        ([b'+' | b'-', b'Y'], [b'+' | b'-', b'X']) => Some((two, one)),
        ([b'+' | b'-', b'X'], [b'+' | b'-', b'Y']) => Some((one, two)),
        _ => None,
    }
}

/// 長さを詰めた一行の後ろ。行の初めは 2, 2, 幅の上と下のバイト。
fn packed_row(data: &[u8], width: u32) -> Option<&[u8]> {
    let (&[two, again, high, low], mut rest) = data.split_first_chunk()?;
    if (two, again) != (2, 2) || u32::from(u16::from_be_bytes([high, low])) != width {
        return None;
    }
    for _ in 0..4 {
        let mut left = width;
        while left > 0 {
            let (&code, tail) = rest.split_first()?;
            let (count, bytes) = if code > 128 { (code & 0x7F, 1) } else { (code, code) };
            left = left.checked_sub(u32::from(count)).filter(|_| count > 0)?;
            rest = tail.get(usize::from(bytes)..)?;
        }
    }
    Some(rest)
}

/// Radiance HDR。幅が 8 から 32767 なら行は長さを詰めてあり、他は 1 画素 4 バイト。
///
/// # 契約
/// - 拒む: FORMAT の行が無い、大きさの行が読めない、幅か高さが 0、画素が足りなければ `None`
/// - 後: A32B32G32R32F @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn hdr(data: &[u8]) -> Option<Info> {
    let (_, mut rest) = line(data)?;
    let mut known = false;
    loop {
        let (text, tail) = line(rest)?;
        rest = tail;
        if text.is_empty() {
            break;
        }
        known = known || matches!(text, b"FORMAT=32-bit_rle_rgbe" | b"FORMAT=32-bit_rle_xyze");
    }
    let (size, mut rest) = line(rest)?;
    let (width, height) = resolution(size)?;
    if !known || width == 0 || height == 0 {
        return None;
    }
    if (8..=0x7FFF).contains(&width) {
        for _ in 0..height {
            rest = packed_row(rest, width)?;
        }
    } else if u64::from(width).saturating_mul(u64::from(height)).saturating_mul(4) > u64::try_from(rest.len()).ok()? {
        return None;
    }
    Some(Info::flat(width, height, format::A32B32G32R32F, FileFormat::Hdr))
}

/// TGA。見出し・識別の欄・色の表があればよく、画素は見ない。
///
/// # 契約
/// - 拒む: 色の表の種類・画像の種類・深さ・大きさがおかしいか、色の表が欠けていれば `None`
/// - 後: 種類と深さで決まる形式 @test(sake::guests d3dximage::the_default_host_matches_windows) @test(tga_needs_only_the_palette)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn tga(data: &[u8]) -> Option<Info> {
    let [identifier, mapped, kind, _, _, low, high, entry, _, _, _, _, w0, w1, h0, h1, depth, _] = array(data, 0)?;
    let entries = u16::from_le_bytes([low, high]);
    let (width, height) = (u16::from_le_bytes([w0, w1]), u16::from_le_bytes([h0, h1]));
    let map = match mapped {
        0 => 0,
        1 if matches!(entry, 15 | 16 | 24 | 32) => u64::from(entries).saturating_mul(u64::from(entry).div_ceil(8)),
        _ => return None,
    };
    let found = match (kind, depth) {
        (1 | 9, 8) if mapped == 1 && entries > 0 => format::P8,
        (2 | 10, 15) => format::X1R5G5B5,
        (2 | 10, 16) => format::A1R5G5B5,
        (2 | 10, 24) => format::R8G8B8,
        (2 | 10, 32) => format::A8R8G8B8,
        (3 | 11, 8) => format::L8,
        _ => return None,
    };
    let need = 18u64.saturating_add(u64::from(identifier)).saturating_add(map);
    if width == 0 || height == 0 || need > u64::try_from(data.len()).ok()? {
        return None;
    }
    Some(Info::flat(u32::from(width), u32::from(height), found, FileFormat::Tga))
}
