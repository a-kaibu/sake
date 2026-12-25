//! `GdipGetImageDecoders` と `GdipGetImageEncoders` の答えの並び (guest/gdipcodec.golden)。
//!
//! 答えは、一つ 76 バイトの ImageCodecInfo (32 ビット) を全部並べた後に、それぞれの名前・説明・拡張子・MIME の文字列と、署名の型と覆いを順に置く。DLL の名前は NULL。Windows の答えるバイト数はこの並びより大きく、残りには何も書かない。

/// 一つの構造体のバイト数。
const RECORD: usize = 76;
/// 読み書きの両方に使える組み込みの形式の旗。
const BOTH: u32 = 0x0001_0007;
/// 読むだけの組み込みの形式の旗。
const DECODES: u32 = 0x0001_0006;

/// 画像の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Codec {
    /// CLSID と形式の GUID の先頭の番号の下の桁。
    number: u8,
    /// 形式の GUID の番号の下の桁。
    format: u8,
    name: &'static str,
    description: &'static str,
    extensions: &'static str,
    mime: &'static str,
    flags: u32,
    signatures: u32,
    pattern: &'static [u8],
    mask: &'static [u8],
}

const BMP: Codec = Codec { number: 0, format: 0xab, name: "Built-in BMP Codec", description: "BMP", extensions: "*.BMP;*.DIB;*.RLE", mime: "image/bmp", flags: BOTH, signatures: 1, pattern: b"BM", mask: &[0xff; 2] };
const JPEG: Codec = Codec { number: 1, format: 0xae, name: "Built-in JPEG Codec", description: "JPEG", extensions: "*.JPG;*.JPEG;*.JPE;*.JFIF", mime: "image/jpeg", flags: BOTH, signatures: 1, pattern: &[0xff, 0xd8], mask: &[0xff; 2] };
const GIF: Codec = Codec { number: 2, format: 0xb0, name: "Built-in GIF Codec", description: "GIF", extensions: "*.GIF", mime: "image/gif", flags: BOTH, signatures: 2, pattern: b"GIF89aGIF87a", mask: &[0xff; 12] };
/// EMF の署名の型。先頭の 40 バイトは見ない。
const EMF_PATTERN: [u8; 44] = {
    let mut pattern = [0; 44];
    pattern[40] = b' ';
    pattern[41] = b'E';
    pattern[42] = b'M';
    pattern[43] = b'F';
    pattern
};
const EMF_MASK: [u8; 44] = {
    let mut mask = [0; 44];
    mask[40] = 0xff;
    mask[41] = 0xff;
    mask[42] = 0xff;
    mask[43] = 0xff;
    mask
};
const EMF: Codec = Codec { number: 3, format: 0xac, name: "Built-in EMF Codec", description: "EMF", extensions: "*.EMF", mime: "image/x-emf", flags: DECODES, signatures: 1, pattern: &EMF_PATTERN, mask: &EMF_MASK };
const WMF: Codec = Codec { number: 4, format: 0xad, name: "Built-in WMF Codec", description: "WMF", extensions: "*.WMF", mime: "image/x-wmf", flags: DECODES, signatures: 1, pattern: &[0xd7, 0xcd, 0xc6, 0x9a], mask: &[0xff; 4] };
const TIFF: Codec = Codec { number: 5, format: 0xb1, name: "Built-in TIFF Codec", description: "TIFF", extensions: "*.TIF;*.TIFF", mime: "image/tiff", flags: BOTH, signatures: 2, pattern: b"IIMM", mask: &[0xff; 4] };
const PNG: Codec = Codec { number: 6, format: 0xaf, name: "Built-in PNG Codec", description: "PNG", extensions: "*.PNG", mime: "image/png", flags: BOTH, signatures: 1, pattern: b"\x89PNG\r\n\x1a\n", mask: &[0xff; 8] };
const ICO: Codec = Codec { number: 7, format: 0xb5, name: "Built-in ICO Codec", description: "ICO", extensions: "*.ICO", mime: "image/x-icon", flags: DECODES, signatures: 1, pattern: &[0, 0, 1, 0], mask: &[0xff; 4] };

/// 形式の一覧。
#[derive(Clone, Copy, Debug)]
pub struct List {
    codecs: &'static [Codec],
    /// Windows の答えるバイト数。[`written`] の長さより大きい。
    size: usize,
}

impl List {
    /// 形式の数。
    #[must_use]
    pub const fn number(self) -> usize {
        self.codecs.len()
    }

    /// 出力先に求めるバイト数。
    #[must_use]
    pub const fn size(self) -> usize {
        self.size
    }
}

/// 読める形式。
pub const DECODERS: List = List { codecs: &[BMP, JPEG, GIF, EMF, WMF, TIFF, PNG, ICO], size: 1696 };
/// 書ける形式。
pub const ENCODERS: List = List { codecs: &[BMP, JPEG, GIF, TIFF, PNG], size: 1040 };

impl Codec {
    const fn strings(&self) -> [&'static str; 4] {
        [self.name, self.description, self.extensions, self.mime]
    }
}

/// 番地 `base` に置く `list` の答えの、書くバイト。番地が 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: 長さは [`List::size`] 以下 @kani はしない (単体テストと PBT)
#[must_use]
pub fn written(list: List, base: u32) -> Option<Vec<u8>> {
    let mut records = Vec::new();
    let mut tails = Vec::new();
    let start = list.codecs.len().checked_mul(RECORD)?;
    for codec in list.codecs {
        let guid = |out: &mut Vec<u8>, first: u32, rest: [u8; 12]| {
            out.extend_from_slice(&first.to_le_bytes());
            out.extend_from_slice(&rest);
        };
        // {557cf40x-1a04-11d3-9a73-0000f81ef32e} と {b96b3cxx-0728-11d3-9d7b-0000f81ef32e}。
        guid(&mut records, 0x557c_f400 | u32::from(codec.number), [0x04, 0x1a, 0xd3, 0x11, 0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e]);
        guid(&mut records, 0xb96b_3c00 | u32::from(codec.format), [0x28, 0x07, 0xd3, 0x11, 0x9d, 0x7b, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e]);
        let address = |tails: &Vec<u8>| base.checked_add(u32::try_from(start.checked_add(tails.len())?).ok()?);
        let mut at = [0; 4];
        for (slot, text) in at.iter_mut().zip(codec.strings()) {
            *slot = address(&tails)?;
            tails.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        let pattern = address(&tails)?;
        tails.extend_from_slice(codec.pattern);
        let mask = address(&tails)?;
        tails.extend_from_slice(codec.mask);
        let [name, description, extensions, mime] = at;
        let width = u32::try_from(codec.pattern.len()).ok()?.checked_div(codec.signatures)?;
        for word in [name, 0, description, extensions, mime, codec.flags, 1, codec.signatures, width, pattern, mask] {
            records.extend_from_slice(&word.to_le_bytes());
        }
    }
    records.append(&mut tails);
    Some(records)
}

#[cfg(test)]
mod tests;
