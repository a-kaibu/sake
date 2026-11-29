//! 地域の情報 (kernel32 の `GetLocaleInfoA`)。
//!
//! 扱う地域は英語 (米国、0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT と
//! LOCALE_SYSTEM_DEFAULT は実行の設定の既定の ANSI コードページの地域 (932 なら日本語、1252 なら英語)
//! を指す。値は Windows 実機で測った文字列 (guest/nls.golden)。

use super::api::{Api, At, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;

/// 地域の情報の関数。
pub static APIS: [Api; 1] = [
    api!("kernel32", "GetLocaleInfoA", get_locale_info_a, 4),
];

/// LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT。
const DEFAULTS: [u32; 2] = [0x0400, 0x0800];
/// 英語 (米国) と日本語 (日本)。
const EN_US: u32 = 0x0409;
const JA_JP: u32 = 0x0411;
/// 数で返す (LOCALE_RETURN_NUMBER)。
const LOCALE_RETURN_NUMBER: u32 = 0x2000_0000;
/// 利用者の上書きを使わない (LOCALE_NOUSEROVERRIDE)。sake に上書きは無いので同じ値。
const LOCALE_NOUSEROVERRIDE: u32 = 0x8000_0000;

/// 情報の種類 (LCTYPE) と、英語 (米国)・日本語 (日本) の値。
const VALUES: [(u32, &str, &str); 9] = [
    (0x0001, "0409", "0411"),
    (0x000B, "437", "932"),
    (0x1004, "1252", "932"),
    (0x1011, "10000", "10001"),
    (0x0059, "en", "ja"),
    (0x005A, "US", "JP"),
    (0x1001, "English", "Japanese"),
    (0x1002, "United States", "Japan"),
    (0x0003, "ENU", "JPN"),
];

/// 地域の情報を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 英語 (米国)・日本語 (日本)・既定でない地域、測っていない種類、数で返せない種類、書けない場所は `Unsupported`
/// - 後: 長さ 0 なら 0 で終わる文字列の長さ、足りれば書いてその長さ、足りなければ (文字列は入るだけ書いて) 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER は DWORD の数を書いて 4 @test(sake::nls nls::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書くか最後のエラーを書く途中で止まる
fn get_locale_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [locale, kind, out, len]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoA";
    let japanese = match locale {
        EN_US => false,
        JA_JP => true,
        default if DEFAULTS.contains(&default) => win.code_page == CodePage::Japanese,
        _ => return Err(unsupported(API, "英語 (米国)・日本語 (日本)・既定でない地域")),
    };
    let number = kind & LOCALE_RETURN_NUMBER != 0;
    let base = kind & !(LOCALE_RETURN_NUMBER | LOCALE_NOUSEROVERRIDE);
    let (_, english, japan) = VALUES.iter().find(|(candidate, _, _)| *candidate == base).ok_or(unsupported(API, "測っていない種類"))?;
    let text = if japanese { *japan } else { *english };
    let bytes = if number {
        // 数の種類は ILANGUAGE (16 進) と、コードページ (10 進)。
        let radix = if base == 0x0001 { 16 } else { 10 };
        let value = u32::from_str_radix(text, radix).map_err(|_| unsupported(API, "数で返せない種類"))?;
        value.to_le_bytes().to_vec()
    } else {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    };
    let need = u32::try_from(bytes.len()).map_err(|_| super::state("地域の情報の長さ"))?;
    if len == 0 {
        return Ok(Reply::Return(need));
    }
    if len < need {
        // Windows 実機は文字列なら場所に入るだけ書いてから失敗し、LOCALE_RETURN_NUMBER なら何も書かない。
        if !number {
            let part = bytes.get(..usize::try_from(len).map_err(|_| super::state("場所の長さ"))?).ok_or(super::state("場所の長さ"))?;
            env.mem(win.process, |mem| mem.write(Va::new(out), part))?.map_err(|_| unsupported(API, "書けない場所"))?;
        }
        return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0);
    }
    env.mem(win.process, |mem| mem.write(Va::new(out), &bytes))?.map_err(|_| unsupported(API, "書けない場所"))?;
    Ok(Reply::Return(need))
}
