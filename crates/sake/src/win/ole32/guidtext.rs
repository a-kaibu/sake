//! GUID と文字列 (ole32 の `StringFromGUID2`・`StringFromCLSID`・`StringFromIID`・`IIDFromString`・`IsEqualGUID`)。
//!
//! 全て Windows 実機 (guest/guidtext.golden) で測った。COM を初期化していなくても働き、最後のエラーは変えない。
//! - 文字列は `{8-4-4-4-12}` の大文字の十六進で 38 字。StringFromGUID2 は終わりの 0 までの 39 字を書いて 39 を返し、入れ物の
//!   大きさが 39 より小さければ (負も) 何も書かずに 0。
//! - StringFromCLSID と StringFromIID は作業の割り当て器 (CoTaskMemAlloc) の 78 バイトのブロックへ書いて S_OK。
//! - IIDFromString は、NULL なら 0 の GUID を書いて S_OK、38 字でなければ何も書かずに E_INVALIDARG。38 字なら `{` で始まらなければ何も
//!   書かずに CO_E_IIDSTRING、`{` で始まれば CLSIDFromString と同じに部品ごとに読めたところまで書き ([`braced`])、正しい形なら
//!   S_OK で他は CO_E_IIDSTRING。ProgID は引かない。
//! - IsEqualGUID は 16 バイトの全てが同じなら TRUE。

use sake_num::{Absent, OrAbsent as _};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::args::DataLength;
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::win::ole32::clsid::write;
use crate::win::ole32::com::{S_OK, com_out};
use sake_ole32_core::guid::{BRACED_LEN, Clsid, OPEN, TEXT_BYTES, TEXT_COUNT, TEXT_UNITS, braced, equality, holds_text, text_bytes};

/// GUID と文字列の関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "IIDFromString", iid_from_string),
    api!(Ole32, "IsEqualGUID", is_equal_guid),
    api!(Ole32, "StringFromCLSID", string_from_clsid),
    api!(Ole32, "StringFromGUID2", string_from_guid2),
    api!(Ole32, "StringFromIID", string_from_iid),
];

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// CO_E_IIDSTRING。
const CO_E_IIDSTRING: u32 = 0x8004_01F4;

/// ゲストの `at` の GUID を読む。
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Clsid, End>)]
fn read_guid(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, at: u32) -> Result<Clsid, End> {
    abi::read_value::<Clsid>(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, Ole32Case::UnreadableGuid)
}

/// `StringFromGUID2(GUID, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない GUID、書けない入れ物は `Unsupported`
/// - 後: 大きさが 39 以上なら [`sake_ole32_core::guid::text_of`] を書いて 39、小さければ (負も) 何も書かず 0。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn string_from_guid2(ctx: &mut Ctx<'_, '_, Ole32>, (id, out, capacity): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "StringFromGUID2";
    if !holds_text(capacity.0.cast_signed()) {
        return Ok(Reply::Return(0));
    }
    let id = read_guid(ctx, API, id.get())?;
    write(ctx, API, out.get(), &text_bytes(&id), TEXT_COUNT)
}

/// `StringFromCLSID(GUID, 文字列の出力先)`。
///
/// # 契約
/// - 拒む: [`allocated_text`] の拒むもの
/// - 後: [`allocated_text`] の答え @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`allocated_text`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn string_from_clsid(ctx: &mut Ctx<'_, '_, Ole32>, (id, out): (Va, Va)) -> Result<Reply, End> {
    allocated_text(ctx, "StringFromCLSID", id.get(), out.get())
}

/// `StringFromIID(GUID, 文字列の出力先)`。
///
/// # 契約
/// - 拒む: [`allocated_text`] の拒むもの
/// - 後: [`allocated_text`] の答え @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`allocated_text`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn string_from_iid(ctx: &mut Ctx<'_, '_, Ole32>, (id, out): (Va, Va)) -> Result<Reply, End> {
    allocated_text(ctx, "StringFromIID", id.get(), out.get())
}

/// 番地 `id` の GUID の文字列を作業の割り当て器のブロックに置き、その番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 読めない GUID、取れないブロック、書けない出力先は `Unsupported`
/// - 後: CoTaskMemFree で返せる 78 バイトのブロックに [`sake_ole32_core::guid::text_of`] を書いて S_OK。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Reply, End>)]
fn allocated_text(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, id: u32, out: u32) -> Result<Reply, End> {
    let id = read_guid(ctx, api, id)?;
    let block = ctx.heap_alloc(TEXT_BYTES)?.ok_or(unsupported(api, Ole32Case::HeapExhausted))?;
    write(ctx, api, block, &text_bytes(&id), S_OK)?;
    com_out(ctx.process(), ctx.env(), api, out, &block.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// `IIDFromString(文字列, GUID の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、読めない文字列は `Unsupported`
/// - 後: NULL は 0 の GUID と S_OK、38 単位でなければ何も書かず E_INVALIDARG、`{` で始まらなければ何も書かず CO_E_IIDSTRING、他は
///   [`braced`] の書く分と、正しい形なら S_OK で他は CO_E_IIDSTRING。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn iid_from_string(ctx: &mut Ctx<'_, '_, Ole32>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "IIDFromString";
    if text.get() == 0 {
        return write(ctx, API, out.get(), &[0; 16], S_OK);
    }
    // 39 単位までに終わりの 0 が無ければ、38 単位より長い。
    let text = abi::read_wide(ctx.process(), ctx.env(), text, TEXT_UNITS).or_unsupported(API, Ole32Case::UnreadableText)?;
    let Some(text) = text.filter(|text| text.units().len() == BRACED_LEN) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    if text.units().first() != Some(&OPEN) {
        return Ok(Reply::Return(CO_E_IIDSTRING));
    }
    let read = braced(text.units());
    let answer = if read.whole { S_OK } else { CO_E_IIDSTRING };
    write(ctx, API, out.get(), read.id.get(..read.written).absent(Absent::PastEnd, &read.id), answer)
}

/// `IsEqualGUID(GUID, GUID)`。
///
/// # 契約
/// - 拒む: 読めない GUID は `Unsupported`
/// - 後: 16 バイトの全てが同じなら 1、他は 0。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn is_equal_guid(ctx: &mut Ctx<'_, '_, Ole32>, (left, right): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "IsEqualGUID";
    let left = read_guid(ctx, API, left.get())?;
    let right = read_guid(ctx, API, right.get())?;
    Ok(Reply::Return(equality(&left, &right)))
}

