//! 例外のハンドラとして呼んでよい関数の印 (SafeSEH): オプションヘッダの DllCharacteristics の
//! IMAGE_DLLCHARACTERISTICS_NO_SEH と、読み込みの設定のディレクトリ (`IMAGE_LOAD_CONFIG_DIRECTORY32`)
//! の SEHandlerTable・SEHandlerCount。
//!
//! Windows の例外の配送は、ハンドラを含むイメージが NO_SEH ならそのハンドラを拒み、表を持つなら
//! 表に載るハンドラ (イメージの中の位置 RVA) だけを呼ぶ。どちらも無いイメージのハンドラは呼ぶ。

use super::{Defect, PeError, rva_u32};

/// IMAGE_DLLCHARACTERISTICS_NO_SEH。
const NO_SEH: u16 = 0x400;
/// 読み込みの設定の、SEHandlerTable と SEHandlerCount の位置。
const TABLE: u32 = 0x40;
const COUNT: u32 = 0x44;

/// イメージのハンドラの許し。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Handlers {
    /// 印が無い: どのハンドラも呼ぶ。
    #[default]
    Any,
    /// NO_SEH: どのハンドラも呼ばない。
    Never,
    /// SafeSEH の表: 載る RVA (小さい順) のハンドラだけを呼ぶ。
    Listed(Vec<u32>),
}

impl Handlers {
    /// イメージの中の位置 `rva` のハンドラを呼んでよいか。
    ///
    /// # 契約
    /// - 後: 印が無ければ真、NO_SEH なら偽、表があれば表に載るときだけ真 @test(safe_handlers_follow_the_image_marks)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub fn allow(&self, rva: u32) -> bool {
        match self {
            Self::Any => true,
            Self::Never => false,
            Self::Listed(table) => table.binary_search(&rva).is_ok(),
        }
    }
}

/// DllCharacteristics `characteristics` と読み込みの設定 (`config` は RVA と大きさ、無ければ `None`)
/// から、望む基底 `base` のイメージ `contents` のハンドラの許し。
///
/// # 契約
/// - 拒む: 表を指すが表がイメージの外なら `Malformed(LoadConfig)`
/// - 後: NO_SEH なら `Never`、設定が表の欄まで届き表が 0 でなければ表の RVA を小さい順に並べた `Listed`、他は `Any` @test(safe_handlers_follow_the_image_marks)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], u32, u16, Option<(u32, u32)>) -> Result<Handlers, PeError>)]
pub(super) fn handlers(contents: &[u8], base: u32, characteristics: u16, config: Option<(u32, u32)>) -> Result<Handlers, PeError> {
    if characteristics & NO_SEH == NO_SEH {
        return Ok(Handlers::Never);
    }
    let Some((rva, len)) = config else {
        return Ok(Handlers::Any);
    };
    let bad = PeError::Malformed(Defect::LoadConfig);
    // 設定の大きさは最初の欄 (Size) が言う。ディレクトリの大きさと短い方まで読む。
    let size = rva_u32(contents, rva).ok_or(bad)?.min(len);
    if size < COUNT.saturating_add(4) {
        return Ok(Handlers::Any);
    }
    let field = |offset: u32| rva.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let (table, count) = (field(TABLE)?, field(COUNT)?);
    if table == 0 {
        return Ok(Handlers::Any);
    }
    let start = table.checked_sub(base).ok_or(bad)?;
    let mut listed = Vec::new();
    for at in 0..count {
        let entry = at.checked_mul(4).and_then(|offset| start.checked_add(offset)).ok_or(bad)?;
        listed.push(rva_u32(contents, entry).ok_or(bad)?);
    }
    listed.sort_unstable();
    Ok(Handlers::Listed(listed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 望む基底。
    const BASE: u32 = 0x40_0000;
    /// 読み込みの設定と表を置く所 (RVA)。
    const CONFIG: u32 = 0x100;
    const TABLE_AT: u32 = 0x200;

    /// `rvas` の表を持つ、大きさ `size` の読み込みの設定を置いたイメージ。
    fn image(size: u32, rvas: &[u32]) -> Vec<u8> {
        let mut contents = vec![0u8; 0x400];
        let mut put = |at: u32, value: u32| {
            let at = usize::try_from(at).unwrap_or(usize::MAX);
            if let Some(slot) = contents.get_mut(at..at.saturating_add(4)) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
        };
        put(CONFIG, size);
        put(CONFIG + TABLE, BASE + TABLE_AT);
        put(CONFIG + COUNT, u32::try_from(rvas.len()).unwrap_or(0));
        for (at, rva) in (0u32..).zip(rvas) {
            put(TABLE_AT.wrapping_add(at.wrapping_mul(4)), *rva);
        }
        contents
    }

    proptest! {
        /// NO_SEH の像はどのハンドラも拒み、表を持つ像は表に載る RVA だけを許し、印の無い像 (設定が無い、
        /// 表の欄まで届かない、表が 0) はどれも許す。表がイメージの外なら壊れた像。
        #[test]
        fn safe_handlers_follow_the_image_marks(rvas in proptest::collection::vec(0u32..0x400, 0..16), probe in 0u32..0x400) {
            let contents = image(0x48, &rvas);
            let listed = handlers(&contents, BASE, 0, Some((CONFIG, 0x48)));
            prop_assert_eq!(listed.as_ref().map(|marks| marks.allow(probe)), Ok(rvas.contains(&probe)));
            prop_assert_eq!(handlers(&contents, BASE, NO_SEH, Some((CONFIG, 0x48))).map(|marks| marks.allow(probe)), Ok(false));
            prop_assert_eq!(handlers(&contents, BASE, 0, None), Ok(Handlers::Any));
            prop_assert_eq!(handlers(&image(0x40, &rvas), BASE, 0, Some((CONFIG, 0x48))), Ok(Handlers::Any));
            prop_assert_eq!(handlers(&contents, BASE, 0, Some((CONFIG, 0x44))), Ok(Handlers::Any));
            let mut no_table = contents.clone();
            if let Some(slot) = no_table.get_mut(0x140..0x144) {
                slot.copy_from_slice(&[0; 4]);
            }
            prop_assert_eq!(handlers(&no_table, BASE, 0, Some((CONFIG, 0x48))), Ok(Handlers::Any));
            let mut outside = contents;
            if let Some(slot) = outside.get_mut(0x140..0x144) {
                slot.copy_from_slice(&(BASE + 0x3FE).to_le_bytes());
            }
            let broken = handlers(&outside, BASE, 0, Some((CONFIG, 0x48)));
            prop_assert_eq!(broken.is_err(), !rvas.is_empty());
        }
    }
}
