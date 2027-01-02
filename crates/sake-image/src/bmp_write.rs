//! BMP のファイルを書く計算。BITMAPFILEHEADER と BITMAPINFOHEADER に、色の覆いかパレットを続ける。
//!
//! GDI+ (`GdipSaveImageToFile`) と WIC の符号化器が使う。各々の欄の値は呼ぶ側が決める。

/// BITMAPFILEHEADER と BITMAPINFOHEADER の大きさ。
const HEADERS: u32 = 54;

/// 行の画素。
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// 画素の数。
    pub width: u32,
    /// 1 画素のビット数。
    pub bits: u32,
}

/// 行 `row` の、4 バイトの倍数にした幅。32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: 画素を収める 4 の倍数で一番小さい数 @test(sake_image::bmp_write::tests::rows_are_whole_words_holding_the_pixels)
#[must_use]
pub fn row_bytes(Row { width, bits }: Row) -> Option<u32> {
    let words = u64::from(width).saturating_mul(u64::from(bits)).div_ceil(32);
    u32::try_from(words.saturating_mul(4)).ok()
}

/// 画素の前に書く内容。
#[derive(Clone, Copy, Debug)]
pub struct Info<'a> {
    /// biWidth。
    pub width: u32,
    /// biHeight (正は下の行から並ぶ)。
    pub height: u32,
    /// biBitCount。
    pub bits: u16,
    /// biCompression。
    pub compression: u32,
    /// biSizeImage。
    pub image_size: u32,
    /// biXPelsPerMeter と biYPelsPerMeter。
    pub per_meter: [u32; 2],
    /// biClrUsed。
    pub used: u32,
    /// biClrImportant。
    pub important: u32,
    /// 見出しの後に続ける色の覆い。
    pub masks: &'a [u32],
    /// 覆いの後に続けるパレット (青・緑・赤・予備)。
    pub colors: &'a [[u8; 4]],
}

/// BITMAPFILEHEADER の大きさの欄まで (大きさ `total`)。
fn filed(total: u32) -> Vec<u8> {
    let mut bytes = Vec::from(*b"BM");
    bytes.extend(total.to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    bytes
}

/// 見出しの biPlanes から biClrImportant まで。
fn described(bytes: &mut Vec<u8>, info: &Info<'_>) {
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(info.bits.to_le_bytes());
    let [across, down] = info.per_meter;
    for word in [info.compression, info.image_size, across, down, info.used, info.important] {
        bytes.extend(word.to_le_bytes());
    }
}

/// 画素 `pixels` バイトのファイルの、画素の前のバイト。ファイルの大きさが 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: bfOffBits は返すバイトの数、bfSize はそれと `pixels` の和 @test(sake_image::bmp_write::tests::the_header_tells_the_size_of_the_file)
#[must_use]
pub fn header(info: &Info<'_>, pixels: u32) -> Option<Vec<u8>> {
    let table = u32::try_from(info.masks.len()).ok()?.checked_add(u32::try_from(info.colors.len()).ok()?)?.checked_mul(4)?;
    let offset = HEADERS.checked_add(table)?;
    let mut bytes = filed(offset.checked_add(pixels)?);
    for word in [offset, 40, info.width, info.height] {
        bytes.extend(word.to_le_bytes());
    }
    described(&mut bytes, info);
    for mask in info.masks {
        bytes.extend(mask.to_le_bytes());
    }
    for color in info.colors {
        bytes.extend(color);
    }
    Some(bytes)
}

/// BITMAPV5HEADER の大きさ。
const V5: u32 = 124;
/// LCS_WINDOWS_COLOR_SPACE ('Win ')。
const WINDOWS_SPACE: u32 = 0x5769_6E20;

/// 不透明度の色の覆い。
#[derive(Clone, Copy, Debug)]
pub struct Alpha(pub u32);

/// [`header`] の代わりに BITMAPV5HEADER を書く。色の覆いは見出しの中に並び、後にも逆の順に並ぶ、色空間は Windows のもので、残りは 0。
/// パレットは持たない。ファイルの大きさが 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: bfOffBits は返すバイトの数、bfSize はそれと `pixels` の和 @test(sake_image::bmp_write::tests::the_header_tells_the_size_of_the_file)
#[must_use]
pub fn v5_header(info: &Info<'_>, Alpha(alpha): Alpha, pixels: u32) -> Option<Vec<u8>> {
    let table = u32::try_from(info.masks.len()).ok()?.checked_mul(4)?;
    let offset = 14_u32.checked_add(V5)?.checked_add(table)?;
    let mut bytes = filed(offset.checked_add(pixels)?);
    for word in [offset, V5, info.width, info.height] {
        bytes.extend(word.to_le_bytes());
    }
    described(&mut bytes, info);
    for word in info.masks.iter().copied().chain([alpha, WINDOWS_SPACE]) {
        bytes.extend(word.to_le_bytes());
    }
    bytes.resize(usize::try_from(14_u32.checked_add(V5)?).ok()?, 0);
    for mask in info.masks.iter().rev() {
        bytes.extend(mask.to_le_bytes());
    }
    Some(bytes)
}

#[cfg(test)]
mod tests;
