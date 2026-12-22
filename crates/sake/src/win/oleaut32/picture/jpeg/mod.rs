//! baseline の JPEG の復号 (OleLoadPicture の絵)。
//!
//! Windows 実機 (guest/olepicture.golden) の画素は、libjpeg の次の三つと全ての画素で一致した:
//! - 係数: Huffman の符号を読み、量子化の表を掛ける (jdhuff.c)。
//! - 整数の精密な逆 DCT (jidctint.c の islow: CONST_BITS 13、PASS1_BITS 2、出力は 1024 で巡る範囲の表)。
//! - 色差の拡大: 4:2:0 は h2v2、4:2:2 は h2v1 の滑らかな拡大 (jdsample.c の fancy。上下の端の外の行は端の行、
//!   左右の端は端の列を特別に扱う)。YCbCr から RGB は jdcolor.c の表 (16 ビットの固定小数点)。
//!
//! 扱うのは SOF0 (8 ビット、Huffman、baseline) の、全ての成分を一つの scan に入れた JPEG。成分は三つ
//! (Y の標本化が 1x1・2x1・2x2 で Cb・Cr が 1x1) か一つ (灰色) で、色差を拡大する場合は縮めた幅が 3 以上
//! (libjpeg-turbo は幅 2 以下を滑らかに拡大しない。Windows では測っていない)。JFIF の解像度の単位は 0
//! (縦横の比だけ) のものを扱う。他は理由を付けて拒む (Windows で測っていない)。

/// 復号した絵 (上から下の行、行ごとに B G R を詰めて並べる)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// 幅 (画素)。
    pub width: u32,
    /// 高さ (画素)。
    pub height: u32,
    /// 成分の数 (3 は YCbCr、1 は灰色)。
    pub components: u8,
    /// 画素 (行ごとに `width * 3` バイトの B G R)。
    pub bgr: Vec<u8>,
}

/// 復号しない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Windows で測っていない形か壊れたデータ (OleLoadPicture の扱わない使い方。docs/apis.toml に載せる)。
    Unsupported(Oleaut32Case),
    /// 内部の不変条件の違反 (どの入力でも起きない)。
    Invariant(&'static str),
}

/// SOF0 の標本の精度 (ビット)。
const PRECISION: u8 = 8;
/// 一つの区画の係数の数。
const BLOCK: usize = 64;
/// 区画の一辺。
const EDGE: usize = 8;

mod bits;
mod color;
mod idct;
#[cfg(kani)]
mod proofs;

use crate::win::cases::Oleaut32Case;
use Refusal::{Invariant, Unsupported};
use self::bits::{Bits, Huffman, extend};
use self::color::{Plane, Sampling, colors};
use self::idct::idct;

/// ジグザグの順の位置から区画の中の位置 (jpeg_natural_order)。
const NATURAL: [u8; BLOCK] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23,
    30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// 一つの成分の宣言 (SOF0)。
#[derive(Clone, Copy, Debug)]
struct Component {
    /// 成分の番号。
    id: u8,
    /// 横の標本化の倍率。
    h: u8,
    /// 縦の標本化の倍率。
    v: u8,
    /// 量子化の表の番号。
    quant: u8,
    /// DC の Huffman の表の番号 (SOS)。
    dc: u8,
    /// AC の Huffman の表の番号 (SOS)。
    ac: u8,
}

/// 読んだ見出し。
#[derive(Debug, Default)]
struct Header {
    /// 量子化の表 (区画の中の位置の順)。
    quant: [Option<[i32; BLOCK]>; 4],
    /// DC の Huffman の表。
    dc: [Option<Huffman>; 4],
    /// AC の Huffman の表。
    ac: [Option<Huffman>; 4],
    /// 幅と高さ。
    size: Option<(u32, u32)>,
    /// 成分。
    components: Vec<Component>,
    /// restart の間隔 (MCU の数、0 は無し)。
    restart: u32,
    /// JFIF の APP0 を読んだ。
    jfif: bool,
}

/// 大きい端の 16 ビット。
///
/// # 契約
/// - 拒む: データの外なら理由
/// - 後: `at` からの 2 バイトの大きい端の値 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Result<usize, Refusal>)]
fn word(data: &[u8], at: usize) -> Result<usize, Refusal> {
    let high = *data.get(at).ok_or(Unsupported(Oleaut32Case::TruncatedJpeg))?;
    let low = *data.get(at.wrapping_add(1)).ok_or(Unsupported(Oleaut32Case::TruncatedJpeg))?;
    Ok(usize::from(high).wrapping_shl(8) | usize::from(low))
}

/// 印の中身 (長さの 2 バイトの後から、長さの終わりまで)。
///
/// # 契約
/// - 拒む: 長さが 2 未満かデータの外なら理由
/// - 後: 中身と、印の次の位置 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Result<(&[u8], usize), Refusal>)]
fn segment(data: &[u8], at: usize) -> Result<(&[u8], usize), Refusal> {
    let length = word(data, at)?;
    if length < 2 {
        return Err(Unsupported(Oleaut32Case::MarkerLengthBelow2));
    }
    let end = at.checked_add(length).ok_or(Unsupported(Oleaut32Case::TruncatedJpeg))?;
    let body = data.get(at.wrapping_add(2)..end).ok_or(Unsupported(Oleaut32Case::TruncatedJpeg))?;
    Ok((body, end))
}

impl Header {
    /// DQT を読む。
    ///
    /// # 契約
    /// - 拒む: 番号が 4 以上か、中身が足りなければ理由
    /// - 後: 表を (8 ビットか 16 ビットの値で) 区画の中の位置の順に覚える @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の表や成分を覚えた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Refusal>)]
    fn quant(&mut self, mut body: &[u8]) -> Result<(), Refusal> {
        while let Some((&head, rest)) = body.split_first() {
            let wide = head >> 4;
            let slot = self.quant.get_mut(usize::from(head & 15)).ok_or(Unsupported(Oleaut32Case::QuantTableIndexAbove3))?;
            let size = match wide {
                0 => 1usize,
                1 => 2,
                _ => return Err(Unsupported(Oleaut32Case::QuantPrecisionOther)),
            };
            let bytes = rest.get(..BLOCK.wrapping_mul(size)).ok_or(Unsupported(Oleaut32Case::TruncatedQuantTable))?;
            let mut table = [0i32; BLOCK];
            for (zigzag, value) in bytes.chunks(size).enumerate() {
                let natural = usize::from(*NATURAL.get(zigzag).ok_or(Invariant("量子化の表の位置"))?);
                let number = value.iter().fold(0i32, |sum, byte| sum.wrapping_shl(8) | i32::from(*byte));
                *table.get_mut(natural).ok_or(Invariant("量子化の表の位置"))? = number;
            }
            *slot = Some(table);
            body = rest.get(BLOCK.wrapping_mul(size)..).ok_or(Unsupported(Oleaut32Case::TruncatedQuantTable))?;
        }
        Ok(())
    }

    /// DHT を読む。
    ///
    /// # 契約
    /// - 拒む: 種類が DC・AC 以外、番号が 4 以上、中身が足りない、または `Huffman::new` が拒めば理由
    /// - 後: 表を覚える @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の表や成分を覚えた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Refusal>)]
    fn huffman(&mut self, mut body: &[u8]) -> Result<(), Refusal> {
        while let Some((&head, rest)) = body.split_first() {
            let head16 = rest.get(..16).ok_or(Unsupported(Oleaut32Case::TruncatedHuffmanTable))?;
            let counts: [u8; 16] = head16.try_into().map_err(|_| Invariant("Huffman の表"))?;
            let total = counts.iter().map(|count| usize::from(*count)).fold(0usize, usize::wrapping_add);
            let values = rest.get(16..16usize.wrapping_add(total)).ok_or(Unsupported(Oleaut32Case::TruncatedHuffmanTable))?.to_vec();
            let table = Huffman::new(&counts, values)?;
            let slots = match head >> 4 {
                0 => &mut self.dc,
                1 => &mut self.ac,
                _ => return Err(Unsupported(Oleaut32Case::OtherHuffmanTableClass)),
            };
            *slots.get_mut(usize::from(head & 15)).ok_or(Unsupported(Oleaut32Case::HuffmanTableIndexAbove3))? = Some(table);
            body = rest.get(16usize.wrapping_add(total)..).ok_or(Unsupported(Oleaut32Case::TruncatedHuffmanTable))?;
        }
        Ok(())
    }

    /// SOF0 を読む。
    ///
    /// # 契約
    /// - 拒む: 二つ目の SOF、8 ビット以外の精度、大きさ 0 (DNL の高さ)、成分の数が 1・3 以外、標本化の倍率が 1..=4 の外、
    ///   中身が足りなければ理由
    /// - 後: 大きさと成分を覚える @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の表や成分を覚えた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Refusal>)]
    fn frame(&mut self, body: &[u8]) -> Result<(), Refusal> {
        if self.size.is_some() {
            return Err(Unsupported(Oleaut32Case::SecondSof));
        }
        if body.first() != Some(&PRECISION) {
            return Err(Unsupported(Oleaut32Case::SamplePrecisionNot8));
        }
        let height = u32::try_from(word(body, 1)?).map_err(|_| Invariant("高さ"))?;
        let width = u32::try_from(word(body, 3)?).map_err(|_| Invariant("幅"))?;
        if width == 0 || height == 0 {
            return Err(Unsupported(Oleaut32Case::JpegZeroSize));
        }
        let count = *body.get(5).ok_or(Unsupported(Oleaut32Case::TruncatedSof))?;
        if count != 1 && count != 3 {
            return Err(Unsupported(Oleaut32Case::ComponentCountOther));
        }
        let table = body.get(6..6usize.wrapping_add(usize::from(count).wrapping_mul(3))).ok_or(Unsupported(Oleaut32Case::TruncatedSof))?;
        for [id, factors, quant] in table.as_chunks::<3>().0.iter().copied() {
            let (h, v) = (factors >> 4, factors & 15);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                return Err(Unsupported(Oleaut32Case::SamplingFactorOutside1To4));
            }
            self.components.push(Component { id, h, v, quant, dc: 0, ac: 0 });
        }
        self.size = Some((width, height));
        Ok(())
    }

    /// SOS を読み、成分の Huffman の表の番号を覚える。
    ///
    /// # 契約
    /// - 拒む: SOF の前、成分の全てを一つの scan に入れていない、SOF に無い成分、baseline でない Ss・Se・Ah・Al、
    ///   中身が足りなければ理由
    /// - 後: 成分ごとの DC・AC の表の番号を覚える @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の表や成分を覚えた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Refusal>)]
    fn scan(&mut self, body: &[u8]) -> Result<(), Refusal> {
        if self.size.is_none() {
            return Err(Unsupported(Oleaut32Case::SosBeforeSof));
        }
        let count = usize::from(*body.first().ok_or(Unsupported(Oleaut32Case::TruncatedSos))?);
        if count != self.components.len() {
            return Err(Unsupported(Oleaut32Case::NonInterleavedScan));
        }
        let table = body.get(1..1usize.wrapping_add(count.wrapping_mul(2))).ok_or(Unsupported(Oleaut32Case::TruncatedSos))?;
        for (component, [id, tables]) in self.components.iter_mut().zip(table.as_chunks::<2>().0.iter().copied()) {
            if component.id != id {
                return Err(Unsupported(Oleaut32Case::ScanComponentOrder));
            }
            component.dc = tables >> 4;
            component.ac = tables & 15;
        }
        let tail = body.get(1usize.wrapping_add(count.wrapping_mul(2))..).ok_or(Unsupported(Oleaut32Case::TruncatedSos))?;
        if tail != [0, 63, 0] {
            return Err(Unsupported(Oleaut32Case::NonBaselineScan));
        }
        Ok(())
    }
}

/// 成分の倍率から形を決める。
///
/// # 契約
/// - 拒む: 一つの成分の倍率が 1x1 でない、三つの成分で Y が 1x1・2x1・2x2 以外か色差が 1x1 でなければ理由
/// - 後: 形 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[Component]) -> Result<Sampling, Refusal>)]
fn sampling(components: &[Component]) -> Result<Sampling, Refusal> {
    match components {
        [gray] if (gray.h, gray.v) == (1, 1) => Ok(Sampling::Gray),
        [_] => Err(Unsupported(Oleaut32Case::GrayNot1x1)),
        [y, cb, cr] if (cb.h, cb.v, cr.h, cr.v) == (1, 1, 1, 1) => match (y.h, y.v) {
            (1, 1) => Ok(Sampling::Full),
            (2, 1) => Ok(Sampling::H2V1),
            (2, 2) => Ok(Sampling::H2V2),
            _ => Err(Unsupported(Oleaut32Case::LumaFactorOther)),
        },
        _ => Err(Unsupported(Oleaut32Case::ChromaNot1x1)),
    }
}

/// 割って切り上げる。
///
/// # 契約
/// - 後: ceil(a / b) (b が 0 なら 0) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize, usize) -> usize)]
const fn up(a: usize, b: usize) -> usize {
    match (a.checked_div(b), a.checked_rem(b)) {
        (Some(quotient), Some(0)) => quotient,
        (Some(quotient), Some(_)) => quotient.wrapping_add(1),
        (None, _) | (_, None) => 0,
    }
}

/// JPEG を復号する。
///
/// # 契約
/// - 拒む: SOI で始まらない、JFIF の APP0 が無いか単位が 0 でない、SOF0 以外の SOF、扱わない標本化 (`sampling`)、
///   色差の縮めた幅が 2 以下、Huffman・量子化の表が無い、圧縮のデータが壊れている、EOI の前に終わるなら理由
/// - 後: 上から下の B G R の画素 (libjpeg の islow と滑らかな拡大と同じ値) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<Image, Refusal>)]
pub fn decode(data: &[u8]) -> Result<Image, Refusal> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) {
        return Err(Unsupported(Oleaut32Case::DataNotStartingWithSoi));
    }
    let mut header = Header::default();
    let mut at = 2usize;
    loop {
        if data.get(at) != Some(&0xFF) {
            return Err(Unsupported(Oleaut32Case::NotAtMarker));
        }
        let marker = *data.get(at.wrapping_add(1)).ok_or(Unsupported(Oleaut32Case::TruncatedJpeg))?;
        at = at.wrapping_add(2);
        match marker {
            0xFF => at = at.wrapping_sub(1),
            0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7 => return Err(Unsupported(Oleaut32Case::StandaloneMarkerInHeader)),
            0xC0 => {
                let (body, next) = segment(data, at)?;
                header.frame(body)?;
                at = next;
            }
            0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err(Unsupported(Oleaut32Case::OtherSofKind)),
            0xC4 => {
                let (body, next) = segment(data, at)?;
                header.huffman(body)?;
                at = next;
            }
            0xC8 => return Err(Unsupported(Oleaut32Case::JpgMarker)),
            0xCC => return Err(Unsupported(Oleaut32Case::ArithmeticTable)),
            0xDB => {
                let (body, next) = segment(data, at)?;
                header.quant(body)?;
                at = next;
            }
            0xDC => return Err(Unsupported(Oleaut32Case::DnlMarker)),
            0xDD => {
                let (body, next) = segment(data, at)?;
                header.restart = u32::try_from(word(body, 0)?).map_err(|_| Invariant("restart の間隔"))?;
                at = next;
            }
            0xE0 => {
                let (body, next) = segment(data, at)?;
                if body.get(..5) == Some(b"JFIF\0") && !header.jfif {
                    if body.get(7) != Some(&0) {
                        return Err(Unsupported(Oleaut32Case::JfifUnitsNotZero));
                    }
                    header.jfif = true;
                }
                at = next;
            }
            0xDA => {
                let (body, next) = segment(data, at)?;
                header.scan(body)?;
                return entropy(&header, data, next);
            }
            0x02..=0xBF | 0xDE | 0xDF | 0xE1..=0xFE => {
                let (_, next) = segment(data, at)?;
                at = next;
            }
            0x00 => return Err(Unsupported(Oleaut32Case::ZeroAfterMarker)),
        }
    }
}

/// 圧縮のデータを読み、絵にする。
///
/// # 契約
/// - 前: `header` は SOS まで読んだ見出し
/// - 拒む: JFIF の APP0 が無い、表が無い、扱わない標本化、色差の縮めた幅が 2 以下、圧縮のデータが壊れている、
///   最後の後が EOI でなければ理由
/// - 後: 上から下の B G R の画素 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Header, &[u8], usize) -> Result<Image, Refusal>)]
fn entropy(header: &Header, data: &[u8], start: usize) -> Result<Image, Refusal> {
    if !header.jfif {
        return Err(Unsupported(Oleaut32Case::JpegWithoutJfif));
    }
    let (width, height) = header.size.ok_or(Unsupported(Oleaut32Case::JpegWithoutSof))?;
    let shape = sampling(&header.components)?;
    let (hmax, vmax) = header.components.iter().fold((1usize, 1usize), |(h, v), c| (h.max(usize::from(c.h)), v.max(usize::from(c.v))));
    let (w, h) = (usize::try_from(width).map_err(|_| Invariant("幅"))?, usize::try_from(height).map_err(|_| Invariant("高さ"))?);
    if shape != Sampling::Gray && shape != Sampling::Full && up(w, hmax) <= 2 {
        return Err(Unsupported(Oleaut32Case::ChromaWidthAtMost2));
    }
    let (mcu_x, mcu_y) = if header.components.len() == 1 { (up(w, EDGE), up(h, EDGE)) } else { (up(w, EDGE.wrapping_mul(hmax)), up(h, EDGE.wrapping_mul(vmax))) };
    let mut planes = Vec::new();
    let mut tables = Vec::new();
    for component in &header.components {
        let (ch, cv) = (usize::from(component.h), usize::from(component.v));
        let (bw, bh) = if header.components.len() == 1 { (mcu_x, mcu_y) } else { (mcu_x.wrapping_mul(ch), mcu_y.wrapping_mul(cv)) };
        let pw = bw.checked_mul(EDGE).ok_or(Unsupported(Oleaut32Case::JpegTooLarge))?;
        let ph = bh.checked_mul(EDGE).ok_or(Unsupported(Oleaut32Case::JpegTooLarge))?;
        planes.push(Plane { width: pw, samples: vec![0u8; pw.checked_mul(ph).ok_or(Unsupported(Oleaut32Case::JpegTooLarge))?] });
        let quant = header.quant.get(usize::from(component.quant)).and_then(Option::as_ref).ok_or(Unsupported(Oleaut32Case::MissingQuantTable))?;
        let dc = header.dc.get(usize::from(component.dc)).and_then(Option::as_ref).ok_or(Unsupported(Oleaut32Case::MissingDcTable))?;
        let ac = header.ac.get(usize::from(component.ac)).and_then(Option::as_ref).ok_or(Unsupported(Oleaut32Case::MissingAcTable))?;
        tables.push((quant, dc, ac, ch, cv));
    }
    let mut bits = Bits { data, at: start, buffer: 0, count: 0 };
    let mut predictions = vec![0i32; header.components.len()];
    let total = mcu_x.checked_mul(mcu_y).ok_or(Unsupported(Oleaut32Case::JpegTooLarge))?;
    let mut restarts = 0u32;
    for mcu in 0..total {
        if mcu != 0 && u32::try_from(mcu).map_err(|_| Invariant("MCU の数"))?.checked_rem(header.restart) == Some(0) {
            bits.restart(restarts)?;
            restarts = restarts.wrapping_add(1);
            predictions.fill(0);
        }
        let (mx, my) = (mcu.checked_rem(mcu_x).ok_or(Invariant("幅 0 の MCU の並び"))?, mcu.checked_div(mcu_x).ok_or(Invariant("幅 0 の MCU の並び"))?);
        for ((&(quant, dc, ac, ch, cv), plane), prediction) in tables.iter().zip(planes.iter_mut()).zip(predictions.iter_mut()) {
            let (ch, cv) = if header.components.len() == 1 { (1, 1) } else { (ch, cv) };
            for by in 0..cv {
                for bx in 0..ch {
                    let coefficients = block(&mut bits, quant, dc, ac, prediction)?;
                    let samples = idct(&coefficients);
                    let x0 = mx.wrapping_mul(ch).wrapping_add(bx).wrapping_mul(EDGE);
                    let y0 = my.wrapping_mul(cv).wrapping_add(by).wrapping_mul(EDGE);
                    for (row, line) in samples.as_chunks::<EDGE>().0.iter().enumerate() {
                        let offset = y0.wrapping_add(row).wrapping_mul(plane.width).wrapping_add(x0);
                        plane.samples.get_mut(offset..offset.wrapping_add(EDGE)).ok_or(Invariant("平面の外の区画"))?.copy_from_slice(line);
                    }
                }
            }
        }
    }
    let mut end = bits.at;
    while data.get(end..end.wrapping_add(2)) == Some(&[0xFF, 0xFF]) {
        end = end.wrapping_add(1);
    }
    if data.get(end..end.wrapping_add(2)) != Some(&[0xFF, 0xD9]) {
        return Err(Unsupported(Oleaut32Case::JpegNotEndingWithEoi));
    }
    let bgr = colors(&planes, shape, w, h)?;
    Ok(Image { width, height, components: u8::try_from(header.components.len()).map_err(|_| Invariant("成分の数"))?, bgr })
}

/// 一つの区画の係数を読み、量子化を戻す。
///
/// # 契約
/// - 拒む: 63 を超える AC の位置、`Bits` の拒むものは理由
/// - 後: 区画の中の位置の順の係数 (DC は前の DC との差を足す) @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: bits, prediction
/// - 失敗: 変えうる bits, prediction — 読む途中で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Bits, &[i32; _], &Huffman, &Huffman, &mut i32) -> Result<[i32; _], Refusal>)]
fn block(bits: &mut Bits<'_>, quant: &[i32; BLOCK], dc: &Huffman, ac: &Huffman, prediction: &mut i32) -> Result<[i32; BLOCK], Refusal> {
    let mut coefficients = [0i32; BLOCK];
    let size = bits.decode(dc)?;
    if size > 15 {
        return Err(Unsupported(Oleaut32Case::DcDiffOver15Bits));
    }
    let diff = extend(bits.number(size)?, size);
    *prediction = prediction.wrapping_add(diff);
    let first = quant.first().copied().ok_or(Invariant("量子化の表"))?;
    *coefficients.first_mut().ok_or(Invariant("係数"))? = prediction.wrapping_mul(first);
    let mut k = 1usize;
    while k < BLOCK {
        let symbol = bits.decode(ac)?;
        let (run, size) = (usize::from(symbol >> 4), symbol & 15);
        if size == 0 {
            if run != 15 {
                break;
            }
            k = k.wrapping_add(16);
            continue;
        }
        k = k.wrapping_add(run);
        let natural = usize::from(*NATURAL.get(k).ok_or(Unsupported(Oleaut32Case::AcPositionOver63))?);
        let value = extend(bits.number(size)?, size);
        let q = quant.get(natural).copied().ok_or(Invariant("量子化の表"))?;
        *coefficients.get_mut(natural).ok_or(Invariant("係数"))? = value.wrapping_mul(q);
        k = k.wrapping_add(1);
    }
    if k > BLOCK {
        return Err(Unsupported(Oleaut32Case::AcPositionOver63));
    }
    Ok(coefficients)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Refusal, decode};

    /// guest/olepicture.rc の RCDATA (16 ビットの語の並び) の JPEG。
    fn fixtures() -> Vec<Vec<u8>> {
        let rc = include_str!("../../../../../../../guest/olepicture.rc");
        let mut images = Vec::new();
        for block in rc.split("BEGIN").skip(1) {
            let body = block.split("END").next().unwrap();
            let mut bytes = Vec::new();
            for word in body.split(',') {
                let word = word.trim();
                if word.is_empty() {
                    continue;
                }
                let value = u16::from_str_radix(word.trim_start_matches("0x"), 16).unwrap();
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            images.push(bytes);
        }
        images
    }

    #[test]
    fn every_measured_jpeg_decodes() {
        let images = fixtures();
        assert_eq!(images.len(), 7);
        for image in images {
            let decoded = decode(&image).unwrap();
            assert_eq!(decoded.bgr.len(), usize::try_from(decoded.width * decoded.height * 3).unwrap());
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        /// 壊したデータは扱わない使い方として拒むか復号し、内部の不変条件を破らない。
        #[test]
        fn broken_jpegs_are_refused_or_decoded(pick in 0usize..7, edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>(), 0u8..3), 1..5)) {
            let mut image = fixtures().swap_remove(pick);
            for (at, value, kind) in edits {
                let at = at.index(image.len().max(1));
                match kind {
                    0 => image[at] = value,
                    1 => image.truncate(at),
                    _ => image.insert(at, value),
                }
                if image.is_empty() {
                    break;
                }
            }
            if let Err(refusal) = decode(&image) {
                prop_assert!(matches!(refusal, Refusal::Unsupported(_)), "{refusal:?}");
            }
        }
    }
}
