//! kernel32 の CompareStringA。
//!
//! Windows 実機 (guest/krkrboot.golden) で測った規則: LOCALE_USER_DEFAULT で、比べ方が 0 か NORM_IGNORECASE なら、同じ
//! バイトの列 (長さを渡す・-1 で終わりの 0 まで・空) は CSTR_EQUAL。プロセスで最初の呼び出しは最後のエラーを 0
//! (ERROR_SUCCESS) にし、それより後の呼び出しは変えない。違う列の並びの順は、Windows の並べ方の重みを実機で
//! 測るまで扱わない。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::kernel32::codepage::{Length, read_bytes};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 文字列を比べる関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "CompareStringA", compare_string_a),
];

/// LOCALE_USER_DEFAULT。
const LOCALE_USER_DEFAULT: u32 = 0x0400;
/// NORM_IGNORECASE。
const NORM_IGNORECASE: u32 = 0x1;
/// 同じ (CSTR_EQUAL)。
const CSTR_EQUAL: u32 = 2;

/// 並べ方の準備 (プロセスで最初の CompareStringA が最後のエラーを 0 にする、guest/krkrboot.golden の compare.same)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sorting {
    /// まだ比べていない。
    #[default]
    Unready,
    /// 一度比べた。
    Ready,
}

/// 比べる長さの引数。
///
/// # 契約
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、0 以上はその数 @test(the_krkrboot_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(u32) -> Result<Length, End>)]
fn length(value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count >= 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported("CompareStringA", Kernel32Case::LengthBelowMinus1)),
    }
}

/// 比べる文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`
/// - 後: `len` のバイト (-1 なら終わりの 0 の前まで) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Vec<u8>, End>)]
fn text(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32, len: u32) -> Result<Vec<u8>, End> {
    let len = length(len)?;
    let mut bytes = read_bytes(ctx.process(), ctx.env(), at, len)?.ok_or(unsupported("CompareStringA", Kernel32Case::UnreadableString))?;
    if matches!(len, Length::Terminated) {
        bytes.pop();
    }
    Ok(bytes)
}

/// # 契約
/// - 拒む: LOCALE_USER_DEFAULT の他の地域、0・NORM_IGNORECASE の他の比べ方、-1 より小さい長さ、読めない文字列、違うバイトの列は `Unsupported`
/// - 後: 同じバイトの列なら CSTR_EQUAL。プロセスで最初の呼び出しなら最後のエラーを 0 にする (guest/krkrboot.golden の compare.*) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn compare_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, first, first_len, second, second_len): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CompareStringA";
    if locale != LOCALE_USER_DEFAULT {
        return Err(unsupported(API, Kernel32Case::OtherLocale));
    }
    if flags & !NORM_IGNORECASE != 0 {
        return Err(unsupported(API, Kernel32Case::OtherCompareFlags));
    }
    if text(ctx, first, first_len)? != text(ctx, second, second_len)? {
        return Err(unsupported(API, Kernel32Case::DifferentBytes));
    }
    if ctx.dll().sorting == Sorting::Unready {
        ctx.dll_mut().sorting = Sorting::Ready;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(CSTR_EQUAL))
}
