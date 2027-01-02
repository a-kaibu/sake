//! macOS 26 の APFS の名前の決まり。実機の記録は kikizake の mac/objc/filenames・filenames-planes。
//!
//! 二つの名前は、正準分解して大文字小文字を完全に畳み (Unicode 17 の CaseFolding の C と F)、もう一度正準分解した形が
//! 同じなら同じ名前。書いた綴りはそのまま残る。割り当ての無い番号や UTF-8 でない並びの名前は作れない。

use unicode_normalization::UnicodeNormalization as _;

mod fold;
mod refused;

/// 名前の長さの上限 (UTF-16 の単位の数)。
pub const LONGEST: usize = 255;

/// 比べるための形が無い名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    /// 作れない名前 (作る呼び出しは `EILSEQ`、探す呼び出しは無い名前)。
    Illegal,
    /// 扱いを測っていない番号を含む。
    Unmeasured,
}

/// `name` を比べるための形。
///
/// # 契約
/// - 後: 記録で同じ名前だった二つは同じ形、違った二つは違う形 @test(every_recorded_pair_has_one_key)
///
/// # Errors
/// 作れないか、測っていない名前なら [`Unusable`]。
pub fn key(name: &[u8]) -> Result<Vec<u8>, Unusable> {
    let text = std::str::from_utf8(name).map_err(|_| Unusable::Illegal)?;
    if text.chars().any(|character| refused::refused(u32::from(character))) {
        return Err(Unusable::Illegal);
    }
    if !text.chars().all(|character| refused::measured(u32::from(character))) {
        return Err(Unusable::Unmeasured);
    }
    let folded: String = text.nfd().flat_map(fold::fold).nfd().collect();
    Ok(folded.into_bytes())
}

/// `name` が長さの上限を超えるか。UTF-8 でない名前はバイトで数える。
///
/// # 契約
/// - 後: UTF-16 で [`LONGEST`] を超える @test(length_is_counted_in_sixteen_bit_units)
#[must_use]
pub fn too_long(name: &[u8]) -> bool {
    let length = match std::str::from_utf8(name) {
        Ok(text) => text.encode_utf16().count(),
        Err(_) => name.len(),
    };
    length > LONGEST
}

#[cfg(test)]
mod tests;
