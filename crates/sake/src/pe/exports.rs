//! export の表 (`IMAGE_EXPORT_DIRECTORY`): DLL が他のイメージへ見せる関数とデータ。
//!
//! アドレスの表の項目は、イメージの中の位置 (RVA) か、表のディレクトリの範囲を指すなら別の
//! DLL の名前つきの項目への転送 (`"MODULE.Name"` または `"MODULE.#序数"`) である。名前の表は
//! 名前の順に並び、序数の表がアドレスの表の位置を引く。

use super::{Defect, MAX_IMPORTS, PeError, name_at, rva_u32};
use crate::guest::host_len;

/// 一つの export。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Export {
    /// イメージの中の位置 (RVA)。
    Code(u32),
    /// 別の DLL の export への転送 (表に書かれたまま)。
    Forward(String),
}

/// export の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exports {
    /// 最初の項目の序数。
    pub base: u32,
    /// アドレスの表 (序数 - base の位置)。空きの項目は `None`。
    pub entries: Vec<Option<Export>>,
    /// 名前と、アドレスの表の位置。
    pub names: Vec<(String, u32)>,
}

impl Exports {
    /// 名前で引く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: その名前が無い、または指す項目が空なら `None`
    /// - 後: 名前 `name` (大文字小文字を区別する) の export @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
    pub fn by_name(&self, name: &str) -> Option<&Export> {
        let (_, index) = self.names.iter().find(|(entry, _)| entry == name)?;
        self.entries.get(host_len(*index))?.as_ref()
    }

    /// 序数で引く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 序数が基底より小さい、表の外、または項目が空なら `None`
    /// - 後: 序数 `ordinal` の export @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
    pub fn by_ordinal(&self, ordinal: u32) -> Option<&Export> {
        let index = ordinal.checked_sub(self.base)?;
        self.entries.get(host_len(index))?.as_ref()
    }
}

/// export のディレクトリ (`rva` から `len` バイト) を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 欄や表がイメージの外、数があふれる、名前の数が関数の数より多い、指し先がイメージの外、または名前の序数が表の外なら `Malformed(Export)`
/// - 後: 基底、関数の表 (0 は空、ディレクトリの中は転送、その他はコード)、名前と表の位置の組
/// - 失敗: 何も変えない
pub(super) fn exports(contents: &[u8], rva: u32, len: u32) -> Result<Exports, PeError> {
    let bad = PeError::Malformed(Defect::Export);
    let end = rva.checked_add(len).ok_or(bad)?;
    let field = |offset: u32| rva.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let (base, functions, named) = (field(16)?, field(20)?, field(24)?);
    let (addresses, names, ordinals) = (field(28)?, field(32)?, field(36)?);
    if host_len(functions) > MAX_IMPORTS || named > functions {
        return Err(bad);
    }
    let mut entries = Vec::new();
    for index in 0..functions {
        let at = index.checked_mul(4).and_then(|offset| addresses.checked_add(offset)).ok_or(bad)?;
        let target = rva_u32(contents, at).ok_or(bad)?;
        entries.push(match target {
            0 => None,
            inside if (rva..end).contains(&inside) => Some(Export::Forward(forward(contents, inside)?)),
            code if host_len(code) < contents.len() => Some(Export::Code(code)),
            _ => return Err(bad),
        });
    }
    let mut listed = Vec::new();
    for index in 0..named {
        let name = index.checked_mul(4).and_then(|offset| names.checked_add(offset)).and_then(|at| rva_u32(contents, at)).ok_or(bad)?;
        let at = index.checked_mul(2).and_then(|offset| ordinals.checked_add(offset)).ok_or(bad)?;
        let pair = contents.get(host_len(at)..host_len(at).checked_add(2).ok_or(bad)?).ok_or(bad)?;
        let position = u32::from(u16::from_le_bytes(pair.try_into().map_err(|_| bad)?));
        if position >= functions {
            return Err(bad);
        }
        listed.push((name_at(contents, name)?, position));
    }
    Ok(Exports { base, entries, names: listed })
}

/// 転送先の名前 (`MODULE.Name`)。点が一つ以上あり、両側が空でない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 名前に点が無い、または点の両側のどちらかが空なら `Malformed(Export)`
/// - 後: 転送先の名前 `MODULE.Name`
/// - 失敗: 何も変えない
fn forward(contents: &[u8], rva: u32) -> Result<String, PeError> {
    let text = name_at(contents, rva)?;
    match text.rsplit_once('.') {
        Some((module, symbol)) if !module.is_empty() && !symbol.is_empty() => Ok(text),
        Some(_) | None => Err(PeError::Malformed(Defect::Export)),
    }
}
