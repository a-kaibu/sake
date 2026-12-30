//! 整数の対応表を引く関数 (shlwapi の序数 198 の `SHSearchMapInt`)。
//!
//! Windows 実機 (guest/shlmisc.golden の search): 鍵の配列を初めから順に比べ、初めに同じ鍵の番号の値を返す。無いか、数が 0 以下なら
//! -1。最後のエラーは変えない。

use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

#[cfg(test)]
mod tests;

/// 無い鍵の答え (-1)。
const MISSING: u32 = u32::MAX;
/// 整数一つのバイトの数。
const WORD: u32 = 4;

/// `SHSearchMapInt(鍵の配列, 値の配列, 数, 鍵)`。
///
/// # 契約
/// - 拒む: 読めない配列は例外
/// - 後: `keys` の初めの `key` と同じ番号の `values` の値、無ければ -1。最後のエラーは変えない @test(sake-shlwapi-core::search tests::the_first_equal_key_wins) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn sh_search_map_int(mut guest: Guest<'_>, (keys, values, count, key): (Va, Va, DataLength, Number)) -> Result<Answer, Halt> {
    // 数は符号付きで、負なら一つも無い。
    for index in 0..count.0.cast_signed() {
        let offset = index.cast_unsigned().wrapping_mul(WORD);
        let found = u32::from_le_bytes(guest.read(Va::new(keys.get().wrapping_add(offset)))?);
        if found == key.0 {
            return Ok(Answer::new(u32::from_le_bytes(guest.read(Va::new(values.get().wrapping_add(offset)))?)));
        }
    }
    Ok(Answer::new(MISSING))
}
