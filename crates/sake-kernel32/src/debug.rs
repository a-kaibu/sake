//! デバッガへの文字列 (kernel32 の `OutputDebugStringA`・`OutputDebugStringW`)。
//!
//! Windows は終わりの 0 まで読んだ文字列を、デバッガが受け取る例外として起こす。デバッガが無ければ、その例外を自分の枠の中で
//! 捕まえて戻る (guest/dbgstrw.golden・dbgstra.golden)。sake のプロセスにはデバッガが付かない (`IsDebuggerPresent` は 0) ので、
//! ゲストに見えるのは、文字列を読むときのアクセス違反と、ベクタ化されたハンドラの見る例外 (guest/dbgstrv.golden・dbgstrb.golden) になる。

use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::encoding::Encoding;
use sake::win::kernel32::Kernel32;
use crate::codepage::{Length, read_units};
use sake::win::kernel32::codepage::ansi;
use sake::win::kernel32::heap::alloc_bytes;
use sake::win::kernel32::lstr::length_of;
use sake::win::kernel32::seh::Request;
use sake::win::kernel32::seh::print::{Printed, Text};
use sake::win::kernel32::seh::unwind::RAISE_SITE;
use sake::win::kernel32::seh::vectored::List;
use sake::win::{Reply, access_violation, state};

/// ANSI の文字列を渡す関数の名前。
const ANSI: &str = "OutputDebugStringA";
/// UTF-16 の文字列を渡す関数の名前。
const WIDE: &str = "OutputDebugStringW";

/// デバッガへの文字列の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "OutputDebugStringA", portable output_debug_string_a),
    api!(Kernel32, "OutputDebugStringW", portable output_debug_string_w),
];

/// UTF-16 の文字列 `text` (終わりの 0 を除く。NULL なら `None`) の例外を求める。ANSI の文字列 (NULL なら空の UTF-16 の文字列も) をプロセスのヒープに置く。
///
/// # 契約
/// - 拒む: ANSI のコードページにできない文字 (1252 の、測っていない文字) か、ヒープが尽きれば `End`
/// - 後: 終わりの 0 を含む単位の数と番地の組を持つ求め。NULL は長さ 1 の空の文字列で、番地は NULL でない @test(sake::guests dbgstrv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープから取った後で止まる
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, &[u16]) -> Result<Printed, End>)]
fn printed_wide(ctx: &mut Ctx<'_, '_, Kernel32>, text: u32, units: &[u16]) -> Result<Printed, End> {
    let bytes = ansi(units, ctx.core().code_page).ok_or(unsupported(WIDE, Kernel32Case::CharNotIn1252))?;
    let too_long = || unsupported(WIDE, Kernel32Case::DebugStringMemory);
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
    Ok(Printed { wide: Some(wide), ansi: Text { at, count }, held: Some(at), address: ctx.at().eip.wrapping_add(RAISE_SITE) })
}

/// ANSI の文字列 `text` (終わりの 0 を除いて `length` バイト) の例外を求める。NULL なら空の文字列をプロセスのヒープに置く。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `End`
/// - 後: 終わりの 0 を含むバイト数と渡された番地の求め。NULL は長さ 1 の空の文字列で、番地は NULL でない @test(sake::guests dbgstrb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープから取る途中で止まる
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Printed, End>)]
fn printed_ansi(ctx: &mut Ctx<'_, '_, Kernel32>, text: u32, length: u32) -> Result<Printed, End> {
    let held = if text == 0 {
        Some(alloc_bytes(ctx, 1, true)?.ok_or(unsupported(ANSI, Kernel32Case::DebugStringMemory))?)
    } else {
        None
    };
    let ansi = Text { at: held.absent(Absent::Omitted, text), count: length.wrapping_add(1) };
    Ok(Printed { wide: None, ansi, held, address: ctx.at().eip.wrapping_add(RAISE_SITE) })
}

/// 文字列 `text` をデバッガへ渡す。
///
/// # 契約
/// - 拒む: メモリの経路の障害と [`printed_ansi`]・[`printed_wide`] の拒むものなら `End`
/// - 後: 文字列を終わりの 0 まで読み、ベクタ化された例外のハンドラがあれば文字列の例外を配る求め ([`sake::win::kernel32::seh::print`])、無ければ (見るものが無い) 戻る。最後のエラーは変えない。読めないアドレスに着いたら、呼んだ位置の access violation の答え @test(sake::guests dbgstra::the_default_host_matches_windows) @test(sake::guests dbgstrw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列をヒープに置く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Encoding) -> Result<Reply, End>)]
fn output(ctx: &mut Ctx<'_, '_, Kernel32>, text: u32, encoding: Encoding) -> Result<Reply, End> {
    let watched = ctx.dll().vectored.following(List::Exceptions, None).is_some();
    let mut length = 0;
    if text != 0 {
        let eip = ctx.at().eip;
        match abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, encoding, text))? {
            Ok(len) => length = len,
            Err(fault) => return Ok(Reply::Raise(access_violation(eip, fault))),
        }
    }
    if !watched {
        return Ok(Reply::Return(0));
    }
    let printed = match encoding {
        Encoding::Ansi => printed_ansi(ctx, text, length)?,
        Encoding::Wide => {
            let units = read_units(ctx.process(), ctx.env(), text, Length::Counted(length))?.ok_or(state("長さを数えた文字列を読めない"))?;
            printed_wide(ctx, text, &units)?
        }
    };
    Ok(Reply::Seh(Request::Print(printed)))
}

/// # 契約
/// - 拒む: [`output`] の拒むものなら `End`
/// - 後: [`output`] の答え @test(sake::guests dbgstra::the_default_host_matches_windows) @test(sake::guests dbgstrb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列をヒープに置く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn output_debug_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (Va,)) -> Result<Reply, End> {
    output(ctx, text.get(), Encoding::Ansi)
}

/// # 契約
/// - 拒む: [`output`] の拒むものなら `End`
/// - 後: [`output`] の答え @test(sake::guests dbgstrw::the_default_host_matches_windows) @test(sake::guests dbgstrv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列をヒープに置く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn output_debug_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (Va,)) -> Result<Reply, End> {
    output(ctx, text.get(), Encoding::Wide)
}
