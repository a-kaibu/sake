//! 整数の対応表を引く関数 (shlwapi の序数 198 の `SHSearchMapInt`)。
//!
//! Windows 実機 (guest/shlmisc.golden の search): 鍵の配列を初めから順に比べ、初めに同じ鍵の番号の値を返す。無いか、数が 0 以下なら
//! -1。最後のエラーは変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{DataLength, Number};
use crate::win::ctx::Ctx;

use super::Shlwapi;

/// 対応表を引く関数。
pub static APIS: [Api; 1] = [
    api!(Shlwapi, "SHSearchMapInt", typed sh_search_map_int),
];

/// 無い鍵の答え (-1)。
const MISSING: u32 = u32::MAX;

/// 数が `count` の 4 バイトの整数の配列の、`index` 番目の位置 (バイトの数)。
///
/// # 契約
/// - 拒む: 数が 0 以下か、`index` が数以上なら `None`
/// - 後: `index` の 4 倍 @kani(search_places)
///
/// 篩型で絞らない: 数はどの値でも (範囲を確かめるだけ)
const fn place(count: i32, index: u32) -> Option<u32> {
    if count <= 0 || index >= count.unsigned_abs() {
        return None;
    }
    Some(index.wrapping_mul(4))
}

/// # 契約
/// - 拒む: kome の失敗は `End`。読めない配列はアクセス違反の答え
/// - 後: `keys` の初めの `key` と同じ番号の `values` の値、無ければ -1。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, Number)) -> Result<Reply, End>)]
fn sh_search_map_int(ctx: &mut Ctx<'_, '_, Shlwapi>, (keys, values, count, key): (Va, Va, DataLength, Number)) -> Result<Reply, End> {
    let mut index = 0u32;
    while let Some(place) = place(count.0.cast_signed(), index) {
        let found = match ctx.read_or_raise::<u32>(keys.wrapping_add(place))? {
            Ok(found) => found,
            Err(raise) => return Ok(raise),
        };
        if found == key.0 {
            return Ok(match ctx.read_or_raise::<u32>(values.wrapping_add(place))? {
                Ok(value) => Reply::Return(value),
                Err(raise) => raise,
            });
        }
        index = index.wrapping_add(1);
    }
    Ok(Reply::Return(MISSING))
}
