//! デバッガへの文字列 (kernel32 の `OutputDebugStringW`)。
//!
//! Windows は終わりの 0 まで読んだ文字列を、デバッガが受け取る例外として起こす。デバッガが無ければ、その例外を自分の枠の中で
//! 捕まえて戻る (guest/dbgstrw.golden)。sake のプロセスにはデバッガが付かない (`IsDebuggerPresent` は 0) ので、
//! ゲストに見えるのは、文字列を読むときのアクセス違反と、ベクタ化されたハンドラの見る例外 (guest/dbgstrv.golden) になる。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::encoding::Encoding;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::{Length, ansi, read_units};
use crate::win::kernel32::heap::alloc_bytes;
use crate::win::kernel32::lstr::length_of;
use crate::win::kernel32::seh::Request;
use crate::win::kernel32::seh::print::{Printed, Text};
use crate::win::kernel32::seh::unwind::RAISE_SITE;
use crate::win::kernel32::seh::vectored::List;
use crate::win::{Reply, access_violation, state};

/// 関数の名前。
const API: &str = "OutputDebugStringW";

/// デバッガへの文字列の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "OutputDebugStringW", output_debug_string_w),
];

/// 文字列 `text` (終わりの 0 を除く。NULL なら `None`) の例外を求める。ANSI の文字列 (NULL なら空の UTF-16 の文字列も) をプロセスのヒープに置く。
///
/// # 契約
/// - 拒む: ANSI のコードページにできない文字 (1252 の、測っていない文字) か、ヒープが尽きれば `End`
/// - 後: 終わりの 0 を含む単位の数と番地の組を持つ求め。NULL は長さ 1 の空の文字列で、番地は NULL でない @test(sake::guests dbgstrv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープから取った後で止まる
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, &[u16]) -> Result<Printed, End>)]
fn printed(ctx: &mut Ctx<'_, '_, Kernel32>, text: u32, units: &[u16]) -> Result<Printed, End> {
    let bytes = ansi(units, ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::CharNotIn1252))?;
    let too_long = || unsupported(API, Kernel32Case::DebugStringMemory);
    let count = u32::try_from(bytes.len()).ok().and_then(|len| len.checked_add(1)).ok_or(too_long())?;
    // ANSI の文字列の後ろの 2 の境に、NULL の代わりの空の UTF-16 の文字列を置く。
    let empty = count.checked_next_multiple_of(2).ok_or(too_long())?;
    let size = empty.checked_add(2).ok_or(too_long())?;
    let at = alloc_bytes(ctx, size, true)?.ok_or(too_long())?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_fault()?.map_err(|_| state("ヒープへ書けない"))?;
    let wide = if text == 0 {
        Text { at: at.wrapping_add(empty), count: 1 }
    } else {
        Text { at: text, count: u32::try_from(units.len()).ok().and_then(|len| len.checked_add(1)).ok_or(too_long())? }
    };
    Ok(Printed { wide, ansi: Text { at, count }, address: ctx.at().eip.wrapping_add(RAISE_SITE) })
}

/// # 契約
/// - 拒む: メモリの経路の障害と [`printed`] の拒むものなら `End`
/// - 後: 文字列を終わりの 0 まで読み、ベクタ化された例外のハンドラがあれば文字列の例外を配る求め ([`crate::win::kernel32::seh::print`])、無ければ (見るものが無い) 戻る。最後のエラーは変えない。読めないアドレスに着いたら、呼んだ位置の access violation の答え @test(sake::guests dbgstrw::the_default_host_matches_windows) @test(sake::guests dbgstrv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列をヒープに置く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn output_debug_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (u32,)) -> Result<Reply, End> {
    let watched = ctx.dll().vectored.following(List::Exceptions, None).is_some();
    let mut length = 0;
    if text != 0 {
        let eip = ctx.at().eip;
        match abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, Encoding::Wide, text))? {
            Ok(len) => length = len,
            Err(fault) => return Ok(Reply::Raise(access_violation(eip, fault))),
        }
    }
    if !watched {
        return Ok(Reply::Return(0));
    }
    let units = read_units(ctx.process(), ctx.env(), text, Length::Counted(length))?.ok_or(state("長さを数えた文字列を読めない"))?;
    printed(ctx, text, &units).map(|printed| Reply::Seh(Request::Print(printed)))
}
