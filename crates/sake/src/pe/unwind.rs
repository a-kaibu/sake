//! x64 の関数の表 (例外のディレクトリ .pdata): 関数の始まり・終わり・巻き戻しの情報の RVA の 12 バイトの並び。
//!
//! x64 の例外は、スタックに繋いだハンドラの鎖でなく、止まった番地の関数をこの表で引いて配る。表は始まりの順に
//! 並び、二分探索で引く。表の中身はイメージの中にあるので、ここは場所だけを持つ。

use super::{Defect, PeError, rva_u32};
use crate::guest::host_len;

/// 表の一つの項目のバイト数。
const ENTRY: u32 = 12;

/// 関数の表の場所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Functions {
    /// 表の始まり (RVA)。
    rva: u32,
    /// 項目の数。
    count: u32,
}

/// 表の一つの項目 (`RUNTIME_FUNCTION`)。どれも RVA。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    /// 関数の始まり。
    pub start: u32,
    /// 関数の終わりの次。
    pub end: u32,
    /// 巻き戻しの情報 (`UNWIND_INFO`)。
    pub unwind: u32,
}

impl Functions {
    /// 項目の数。
    ///
    /// # 契約
    /// - 後: 表の項目の数 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: 数はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.count
    }

    /// イメージ `contents` の表の `index` 番目の項目。
    ///
    /// # 契約
    /// - 拒む: 表かイメージの外なら `None`
    /// - 後: `index` 番目の項目 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の外なら None)
    #[flux_rs::spec(fn(&Self, &[u8], u32) -> Option<Function>)]
    #[must_use]
    pub fn get(&self, contents: &[u8], index: u32) -> Option<Function> {
        if index >= self.count {
            return None;
        }
        let at = index.checked_mul(ENTRY)?.checked_add(self.rva)?;
        Some(Function { start: rva_u32(contents, at)?, end: rva_u32(contents, at.checked_add(4)?)?, unwind: rva_u32(contents, at.checked_add(8)?)? })
    }

    /// イメージ `contents` の、`rva` を含む関数。
    ///
    /// # 契約
    /// - 拒む: `rva` を含む関数が無ければ `None` (葉の関数は表に載らない)。始まりの順に並ばない表では、あっても見つからないことがある
    /// - 後: 始まりから終わりの手前までに `rva` を含む項目 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: 位置はどの値でも (無ければ None)
    #[flux_rs::spec(fn(&Self, &[u8], u32) -> Option<Function>)]
    #[must_use]
    pub fn find(&self, contents: &[u8], rva: u32) -> Option<Function> {
        let (mut low, mut high) = (0u32, self.count);
        while low < high {
            let middle = low.midpoint(high);
            let function = self.get(contents, middle)?;
            if rva < function.start {
                high = middle;
            } else if rva >= function.end {
                low = middle.checked_add(1)?;
            } else {
                return Some(function);
            }
        }
        None
    }
}

/// 例外のディレクトリ `directory` (RVA と大きさ、無ければ `None`) の関数の表。
///
/// # 契約
/// - 拒む: ディレクトリがイメージの外なら `Malformed(Exceptions)`
/// - 後: 大きさに収まる数の項目の表。ディレクトリが無ければ空 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], Option<(u32, u32)>) -> Result<Functions, PeError>)]
pub(super) fn functions(contents: &[u8], directory: Option<(u32, u32)>) -> Result<Functions, PeError> {
    let Some((rva, len)) = directory else { return Ok(Functions::default()) };
    if rva.checked_add(len).is_none_or(|end| host_len(end) > contents.len()) {
        return Err(PeError::Malformed(Defect::Exceptions));
    }
    Ok(Functions { rva, count: len / ENTRY })
}
