//! GIF のファイルを書く計算。Windows の WIC の GIF のエンコーダーが書くバイトと同じ (実機の記録の CRC と比べる)。
//!
//! ファイルは [`header`]、絵ごとの [`image`] と [`data`]、終わりの [`TRAILER`] の順。
//! - 版は GIF89a。色の深さの欄は 7、背景と縦横比は 0。
//! - 色の表は 4 色から 256 色の 2 の冪で、余りは 0。透過色は不透明度 0 の色のうち最後のもの。
//! - 圧縮の符号の長さは表の大きさから始まり、次の符号がその長さに入らなくなれば伸ばす。4095 番まで使う手前で表を捨てる。

use sake_ordered::BTreeMap;

use crate::Size;
use crate::lsb::Bits;

#[cfg(test)]
mod tests;

/// ファイルの終わりの印。
pub const TRAILER: u8 = 0x3B;

/// 表を捨てる、次の符号の番号。
const FULL: u16 = 4095;
/// 符号の一番長いビット数。
const LONGEST: u32 = 12;
/// 一区切りの一番長いバイト数。
const BLOCK: usize = 255;

/// 色の表 (0xAARRGGBB)。
#[derive(Clone, Copy, Debug)]
pub struct Table<'a> {
    colors: &'a [u32],
    bits: u8,
}

impl<'a> Table<'a> {
    /// 1 色から 256 色の表。そうでなければ `None`。
    ///
    /// # 契約
    /// - 後: 色が収まる 2 の冪の表で、4 色より小さくしない @test(windows_files_are_reproduced) @test(a_written_picture_is_read_back)
    #[must_use]
    pub const fn new(colors: &'a [u32]) -> Option<Table<'a>> {
        let bits = match colors.len() {
            1..=4 => 2,
            5..=8 => 3,
            9..=16 => 4,
            17..=32 => 5,
            33..=64 => 6,
            65..=128 => 7,
            129..=256 => 8,
            _ => return None,
        };
        Some(Table { colors, bits })
    }

    /// 旗の下の 3 ビットの、表の大きさ。
    const fn size(self) -> u8 {
        self.bits.saturating_sub(1)
    }

    /// 表の色の数。
    const fn entries(self) -> usize {
        match self.bits {
            2 => 4,
            3 => 8,
            4 => 16,
            5 => 32,
            6 => 64,
            7 => 128,
            _ => 256,
        }
    }

    /// 全体の表 `global` と書くバイトが違うか。全体の表が無ければ違う。
    ///
    /// # 契約
    /// - 後: 不透明度と、足した 0 で揃う長さは比べない @test(windows_files_are_reproduced)
    #[must_use]
    pub fn differs(self, global: Option<Table<'_>>) -> bool {
        let written = |table: Table<'_>| {
            let mut out = Vec::new();
            table.write(&mut out);
            out
        };
        global.is_none_or(|global| written(global) != written(self))
    }

    fn write(self, out: &mut Vec<u8>) {
        for color in self.colors.iter().copied().chain(std::iter::repeat(0)).take(self.entries()) {
            let [blue, green, red, _] = color.to_le_bytes();
            out.extend_from_slice(&[red, green, blue]);
        }
    }

    /// 透過色の番号。不透明度 0 の色が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 不透明度 0 の色のうち最後の番号 @test(windows_files_are_reproduced)
    #[must_use]
    pub fn transparent(self) -> Option<u8> {
        self.colors.iter().rposition(|color| color >> 24 == 0).and_then(|at| u8::try_from(at).ok())
    }
}

/// 画面の大きさの欄 (幅と高さ)。16 ビットに収まらなければ `None`。
///
/// # 契約
/// - 後: 下の桁から並べた幅と高さ @test(windows_files_are_reproduced)
#[must_use]
pub fn screen(size: Size) -> Option<[u8; 4]> {
    let [a, b] = u16::try_from(size.width).ok()?.to_le_bytes();
    let [c, d] = u16::try_from(size.height).ok()?.to_le_bytes();
    Some([a, b, c, d])
}

/// 大きさ `size` の絵の並びの、ファイルの見出し。`global` はファイル全体の色の表。大きすぎれば `None`。
///
/// # 契約
/// - 後: 版と画面の記述と全体の表 @test(windows_files_are_reproduced) @test(a_written_picture_is_read_back)
#[must_use]
pub fn header(size: Size, global: Option<Table<'_>>) -> Option<Vec<u8>> {
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&screen(size)?);
    match global {
        Some(table) => {
            out.extend_from_slice(&[0xF0 | table.size(), 0, 0]);
            table.write(&mut out);
        }
        None => out.extend_from_slice(&[0x70, 0, 0]),
    }
    Some(out)
}

/// 大きさ `size` の絵の、画素の前の部分。`palette` は絵の表 (圧縮の符号の長さを決める)、`local` はここに書く表、
/// `transparent` は透過色の番号。大きすぎれば `None`。
///
/// # 契約
/// - 後: 透過色があれば図形の制御の拡張、絵の記述、局所の表、最初の符号の長さ @test(windows_files_are_reproduced) @test(a_written_picture_is_read_back)
#[must_use]
pub fn image(size: Size, palette: Option<Table<'_>>, local: Option<Table<'_>>, transparent: Option<u8>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    if let Some(transparent) = transparent {
        out.extend_from_slice(&[0x21, 0xF9, 4, 1, 0, 0, transparent, 0]);
    }
    out.extend_from_slice(&[0x2C, 0, 0, 0, 0]);
    out.extend_from_slice(&screen(size)?);
    match local {
        Some(table) => {
            out.push(0x80 | table.size());
            table.write(&mut out);
        }
        None => out.push(0),
    }
    out.push(bits(palette));
    Some(out)
}

/// 圧縮の最初の符号の長さより 1 短いビット数。絵に表を決めなければ 256 色の長さ。
const fn bits(palette: Option<Table<'_>>) -> u8 {
    match palette {
        Some(table) => table.bits,
        None => 8,
    }
}

/// `indices` を、最初の長さが `bits` より 1 長い符号の並びにする。
fn compressed(indices: &[u8], bits: u8) -> Vec<u8> {
    let clear = 1_u16.wrapping_shl(u32::from(bits));
    let (end, first) = (clear.saturating_add(1), clear.saturating_add(2));
    let mut codes = Bits::after(Vec::new());
    let mut width = u32::from(bits).saturating_add(1);
    codes.put(u32::from(clear), width);
    let mut known = BTreeMap::new();
    let mut next = first;
    let mut held: Option<u16> = None;
    let [mask, _] = clear.saturating_sub(1).to_le_bytes();
    for index in indices.iter().map(|&index| index & mask) {
        let Some(prefix) = held else {
            held = Some(u16::from(index));
            continue;
        };
        if let Some(&code) = known.get(&(prefix, index)) {
            held = Some(code);
            continue;
        }
        codes.put(u32::from(prefix), width);
        known.insert((prefix, index), next);
        next = next.saturating_add(1);
        if u32::from(next) > 1_u32.wrapping_shl(width) && width < LONGEST {
            width = width.saturating_add(1);
        }
        if next >= FULL {
            codes.put(u32::from(clear), width);
            known.clear();
            next = first;
            width = u32::from(bits).saturating_add(1);
        }
        held = Some(u16::from(index));
    }
    if let Some(prefix) = held {
        codes.put(u32::from(prefix), width);
    }
    codes.put(u32::from(end), width);
    codes.align();
    std::mem::take(codes.output())
}

/// 色の番号 `indices` (上の行から) の、圧縮して区切りにした画素。番号は絵の表 `palette` のビット数の下の桁だけを使う。
///
/// # 契約
/// - 後: 長さを先に置いた 255 バイトまでの区切りと、終わりの 0 @test(windows_files_are_reproduced) @test(a_written_picture_is_read_back)
#[must_use]
pub fn data(indices: &[u8], palette: Option<Table<'_>>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for block in compressed(indices, bits(palette)).chunks(BLOCK) {
        out.push(u8::try_from(block.len()).ok()?);
        out.extend_from_slice(block);
    }
    out.push(0);
    Some(out)
}
