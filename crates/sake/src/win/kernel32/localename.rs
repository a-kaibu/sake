//! 地域の名前の関数 (kernel32 の `GetUserDefaultLocaleName`)。
//!
//! 利用者の既定の地域は実行の設定の一つの地域 (932 は日本語 (日本)、1252 は英語 (米国)) で、その名前は ja-JP か en-US。
//! Windows 実機で測った規則 (guest/lcdump.golden の user_name.*): 収まれば終わりの 0 を含む単位の数を返し、最後のエラーは
//! 変えない。収まらなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 地域の名前の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "GetUserDefaultLocaleName", get_user_default_locale_name),
];

/// コードページの設定の利用者の既定の地域の名前。
///
/// # 契約
/// - 後: 932 (日本語) なら ja-JP、1252 (西欧) なら en-US @kani(default_locale_names)
#[flux_rs::sig(fn(CodePage) -> &str)]
const fn default_locale_name(code_page: CodePage) -> &'static str {
    match code_page {
        CodePage::Japanese => "ja-JP",
        CodePage::Western => "en-US",
    }
}

/// `GetUserDefaultLocaleName(名前, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 大きさ (単位) に名前と終わりの 0 が収まれば書いて、0 を含む単位の数を返す (最後のエラーは変えない)。収まらなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER (guest/lcdump.golden の user_name.*) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_user_default_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size): (u32, u32)) -> Result<Reply, End> {
    let mut units: Vec<u16> = default_locale_name(ctx.core().code_page).encode_utf16().collect();
    units.push(0);
    let count = u32::try_from(units.len()).map_err(|_| crate::win::state("地域の名前の長さ"))?;
    if size.cast_signed() < count.cast_signed() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let at = ctx.at();
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(name), &bytes).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(count))
}

#[cfg(kani)]
mod proofs;
