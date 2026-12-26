//! x64 の関数の表 (例外のディレクトリ .pdata): 関数の始まり・終わり・巻き戻しの情報の RVA の 12 バイトの並び。
//!
//! x64 の例外は、スタックに繋いだハンドラの鎖でなく、止まった番地の関数をこの表で引いて配る。表は始まりの順に
//! 並び、二分探索で引く。表の中身はイメージの中にあるので、ここは場所だけを持つ。

use sake_win64::unwind::Function;

use super::{Defect, PeError};
use sake_mem::guest::host_len;

/// 関数の表の場所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Functions {
    /// 表の始まり (RVA)。
    rva: u32,
    /// 項目の数。
    count: u32,
}

impl Functions {
    /// 項目の数。
    ///
    /// # 契約
    /// - 後: 表の項目の数 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: 数はどの値でも (欄を返すだけ)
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
    #[must_use]
    pub fn get(&self, contents: &[u8], index: u32) -> Option<Function> {
        contents.get(host_len(self.entry(index)?)..)?.first_chunk().copied().map(Function::from_bytes)
    }

    /// イメージ `contents` の、`rva` を含む関数。
    ///
    /// # 契約
    /// - 拒む: `rva` を含む関数が無ければ `None` (葉の関数は表に載らない)。始まりの順に並ばない表では、あっても見つからないことがある
    /// - 後: 始まりから終わりの手前までに `rva` を含む項目 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: 位置はどの値でも (無ければ None)
    #[must_use]
    pub fn find(&self, contents: &[u8], rva: u32) -> Option<Function> {
        let Ok(found) = self.search(rva, |index| Ok::<_, core::convert::Infallible>(self.get(contents, index)));
        found.map(|(_, function)| function)
    }

    /// `index` 番目の項目の RVA。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: 表の始まりから 12 バイトずつの位置 @test(sake-pe::unwind_search searched_like_the_table_in_memory)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の外なら None)
    #[must_use]
    pub fn entry(&self, index: u32) -> Option<u32> {
        if index >= self.count {
            return None;
        }
        index.checked_mul(Function::BYTES)?.checked_add(self.rva)
    }

    /// `rva` を含む関数を、`read` で項目を読みながら二分探索する。読み手はイメージの写しでもゲストのメモリでもよい。
    ///
    /// # 契約
    /// - 拒む: `read` が断れば、その理由
    /// - 後: `rva` を含む項目とその番号。無いか、項目が読めなければ (`read` の `None`) `None` @test(sake-pe::unwind_search searched_like_the_table_in_memory)
    pub fn search<E>(&self, rva: u32, mut read: impl FnMut(u32) -> Result<Option<Function>, E>) -> Result<Option<(u32, Function)>, E> {
        let (mut low, mut high) = (0u32, self.count);
        while low < high {
            let middle = low.midpoint(high);
            let Some(function) = read(middle)? else { return Ok(None) };
            if rva < function.start {
                high = middle;
            } else if rva >= function.end {
                let Some(next) = middle.checked_add(1) else { return Ok(None) };
                low = next;
            } else {
                return Ok(Some((middle, function)));
            }
        }
        Ok(None)
    }
}

/// 例外のディレクトリ `directory` (RVA と大きさ、無ければ `None`) の関数の表。
///
/// # 契約
/// - 拒む: ディレクトリがイメージの外なら `Malformed(Exceptions)`
/// - 後: 大きさに収まる数の項目の表。ディレクトリが無ければ空 @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさはどの値でも (届かなければ Err で返す)
pub(super) fn functions(image: usize, directory: Option<(u32, u32)>) -> Result<Functions, PeError> {
    let Some((rva, len)) = directory else { return Ok(Functions::default()) };
    if rva.checked_add(len).is_none_or(|end| host_len(end) > image) {
        return Err(PeError::Malformed(Defect::Exceptions));
    }
    Ok(Functions { rva, count: len / Function::BYTES })
}
