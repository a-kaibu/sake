//! user32 の wsprintfA・wsprintfW (呼び出し元が引数を捨てる cdecl の、数の決まらない引数) と wvsprintfA (引数の列の番地を受け取る)。
//!
//! Windows 実機で測った書式 (guest/trialmisc.golden の printf.*、guest/wsprintfw.golden、整数の全ての組は guest/printfint.golden、
//! 出力の上限・`%p`・64 ビットは guest/printfend.golden、文字種を変える文字列は guest/printfset.golden)。書式は
//! `%` 印 幅 `.`精度 大きさ 種類 で、二つの関数は文字の単位 (バイトと UTF-16) と `t` の扱いだけが違う:
//! - 印は `-` と `#` の並び (順は問わない) の後に `0` の並び。`0` の後の `-` と `#` は書式でない文字。幅と精度は 32 ビットで回り込む。
//! - 大きさは `h`、`l`・`w`・`I`・`I32` (どれも 32 ビットで、文字は UTF-16)、`t`、`I64` のどれか一つ。
//! - 整数 (`%d`・`%i`・`%u`・`%x`・`%X`) と `%p` (大文字の 16 進、初めの精度は 8) は [`integer`]、文字列と文字は [`text`]。
//! - `%` の後の書式でない文字は、印・幅・精度・大きさを捨ててその文字だけを書く。途中で終わる書式は何も書かない。
//! - 出力は 1024 文字まで。返す値は書いた文字の数 (終わりの 0 を含めない) で、上限で止まるときは [`Stop`]。
//!
//! 測っていない形 (1252 の表に無い文字を A 版へ書く、932 で変換できない列のある文字列を W 版へ書く、精度が二バイトの `%c` を切る、-1 でない負の精度と `0`・`%p` の組) は
//! 扱わない使い方として止める。
//!
//! 書き出しは [`sake_user32_core::printf::calls`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, concluded};
use sake::win::word::Word;
use sake_user32_core::printf::calls::{self, View, wvsprintf_a};

use crate::{Encoding, User};

mod wide;

/// 書式で文字を書く関数。
pub static APIS: [Api; 3] = [
    wide::variadic_row!("wsprintfA", wide::stacked_a, wide::wsprintf_a, crate::frame::FirstUse::CALLED),
    wide::variadic_row!("wsprintfW", wide::stacked_w, wide::wsprintf_w, crate::frame::FirstUse::BOTH),
    row!(User32, "wvsprintfA", pure(printing) wvsprintf_a, crate::frame::FirstUse::UNMEASURED),
];

/// 書き出しの借りる状態。
fn printing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let width = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (_, _, core, env) = ctx.layers();
    View { code_page: core.code_page, width, guest: Guest::new(env, process) }
}

/// 文字種 `encoding` の可変長引数の関数 `api` の書き出し。
///
/// # 契約
/// - 後: [`calls::write`] と同じ @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, User>, (api, encoding): (&'static str, Encoding), args: (Va, Va, Va)) -> Result<Reply, End> {
    let outcome = calls::write(printing(ctx), encoding, args);
    concluded(ctx, api, outcome)
}
