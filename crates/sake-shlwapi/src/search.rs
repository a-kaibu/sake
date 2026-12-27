//! 整数の対応表を引く関数 (shlwapi の序数 198 の `SHSearchMapInt`)。
//!
//! Windows 実機 (guest/shlmisc.golden の search): 鍵の配列を初めから順に比べ、初めに同じ鍵の番号の値を返す。無いか、数が 0 以下なら
//! -1。最後のエラーは変えない。

use sake::end::End;
use sake::guest::{Item, Va};
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, Number};
use sake::win::ctx::Ctx;

use super::Shlwapi;

/// 対応表を引く関数。
pub static APIS: [Api; 1] = [
    api!(Shlwapi, "SHSearchMapInt", sh_search_map_int),
];

/// 無い鍵の答え (-1)。
const MISSING: u32 = u32::MAX;
/// 整数一つのバイトの数。
const WORD: u32 = 4;

/// # 契約
/// - 拒む: kome の失敗は `End`。読めない配列はアクセス違反の答え
/// - 後: `keys` の初めの `key` と同じ番号の `values` の値、無ければ -1。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, Number)) -> Result<Reply, End>)]
fn sh_search_map_int(ctx: &mut Ctx<'_, '_, Shlwapi>, (keys, values, count, key): (Va, Va, DataLength, Number)) -> Result<Reply, End> {
    // 数は符号付きで、負なら一つも無い。
    for index in 0..count.0.cast_signed() {
        let item = Item { index: index.cast_unsigned(), size: WORD };
        let found = match ctx.read_or_raise::<u32>(keys.item(item))? {
            Ok(found) => found,
            Err(raise) => return Ok(raise),
        };
        if found == key.0 {
            return Ok(match ctx.read_or_raise::<u32>(values.item(item))? {
                Ok(value) => Reply::Return(value),
                Err(raise) => raise,
            });
        }
    }
    Ok(Reply::Return(MISSING))
}
