//! 絵の設定に書いた値と、そこから作る JPEG の表。

use sake_image::jpeg_write::{Chosen, Coding, Custom, Quant, Quality};
use sake_save::Save;

use crate::refusal::Refusal;

/// 書いた配列 (SAFEARRAY の写し)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Array {
    /// 下限。
    pub lower: i32,
    /// 要素を並べたバイト。
    pub bytes: Vec<u8>,
}

/// 書いた値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Written {
    /// 一つの値。
    Value(u32),
    /// 配列。`None` は NULL の配列。
    Array(Option<Array>),
}

impl Written {
    /// 一つの値。
    pub(super) const fn value(&self) -> Option<u32> {
        match self {
            Written::Value(value) => Some(*value),
            Written::Array(_) => None,
        }
    }

    /// 下限が 0 の配列のバイト。NULL と、下限が 0 でない配列は E_INVALIDARG。
    fn bytes(&self) -> Result<&[u8], Refusal> {
        match self {
            Written::Array(Some(Array { lower: 0, bytes })) => Ok(bytes),
            Written::Array(_) | Written::Value(_) => Err(Refusal::InvalidArgument),
        }
    }
}

/// 明るさか色差の、書いた三つの性質。
#[derive(Clone, Copy)]
pub(super) struct Slots<'a> {
    pub quant: Option<&'a Written>,
    pub dc: Option<&'a Written>,
    pub ac: Option<&'a Written>,
}

/// 64 個の 32 ビットの整数。
fn quant(written: &Written, quality: Option<Quality>) -> Result<Quant, Refusal> {
    let (words, rest) = written.bytes()?.as_chunks::<4>();
    let Ok(words) = <&[[u8; 4]; 64]>::try_from(words) else { return Err(Refusal::InvalidArgument) };
    if !rest.is_empty() {
        return Err(Refusal::InvalidArgument);
    }
    Ok(Quant::new(&words.map(i32::from_le_bytes), quality))
}

fn huffman(written: Option<&Written>, taken: fn(&[u8]) -> Option<Coding>) -> Result<Option<Coding>, Refusal> {
    let Some(written) = written else { return Ok(None) };
    taken(written.bytes()?).map(Some).ok_or(Refusal::InvalidArgument)
}

fn chosen(slots: Slots<'_>, quality: Option<Quality>) -> Result<Chosen, Refusal> {
    let quant = match slots.quant {
        Some(written) => Some(quant(written, quality)?),
        None => None,
    };
    Ok(Chosen { quant, dc: huffman(slots.dc, Coding::dc)?, ac: huffman(slots.ac, Coding::ac)? })
}

/// 書いた性質から表を作る。`quality` は書いた画質で、書いた量子化の表はそのときだけ縮める。
///
/// # Errors
///
/// NULL の配列、下限が 0 でない配列、64 個でない量子化の表、受けないハフマン表は E_INVALIDARG。
///
/// # 契約
/// - 後: 書いていない性質は附属書 K の表 @test(sake_windowscodecs_core::encoder::options::tests::written_tables_are_checked_at_initialize)
pub(super) fn custom(luma: Slots<'_>, chroma: Slots<'_>, quality: Option<Quality>) -> Result<Custom, Refusal> {
    Ok(Custom { luma: chosen(luma, quality)?, chroma: chosen(chroma, quality)? })
}
