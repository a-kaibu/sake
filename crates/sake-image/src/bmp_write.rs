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

/// 画素 `pixels` バイトのファイルの、画素の前のバイト。ファイルの大きさが 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: bfOffBits は返すバイトの数、bfSize はそれと `pixels` の和 @test(sake_image::bmp_write::tests::the_header_tells_the_size_of_the_file)
#[must_use]
pub fn header(info: &Info<'_>, pixels: u32) -> Option<Vec<u8>> {
    let table = u32::try_from(info.masks.len()).ok()?.checked_add(u32::try_from(info.colors.len()).ok()?)?.checked_mul(4)?;
    let offset = HEADERS.checked_add(table)?;
    let total = offset.checked_add(pixels)?;
    let mut bytes = Vec::from(*b"BM");
    bytes.extend(total.to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    for word in [offset, 40, info.width, info.height] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(info.bits.to_le_bytes());
    let [across, down] = info.per_meter;
    for word in [info.compression, info.image_size, across, down, info.used, info.important] {
        bytes.extend(word.to_le_bytes());
    }
    for mask in info.masks {
        bytes.extend(mask.to_le_bytes());
    }
    for color in info.colors {
        bytes.extend(color);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests;
