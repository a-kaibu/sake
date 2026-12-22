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

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::win::ole32::clsid::{BRACED_LEN, CLOSE, Clsid, DASH, OPEN, braced, write};
use crate::win::ole32::com::{S_OK, com_out};

#[cfg(kani)]
mod proofs;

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
/// 終わりの 0 を含む文字列の長さ (単位の数)。
const TEXT_UNITS: usize = BRACED_LEN + 1;
/// 波括弧の無い文字列の長さ (終わりの 0 を含まない)。
pub(in crate::win) const PLAIN_LEN: usize = BRACED_LEN - 2;
/// 終わりの 0 を含む文字列の長さ (StringFromGUID2 の答え)。
const TEXT_COUNT: u32 = 39;
/// 終わりの 0 を含む文字列のバイトの数。
const TEXT_BYTES: u32 = 78;
const _: () = assert!(TEXT_UNITS == 39, "TEXT_COUNT と TEXT_BYTES は TEXT_UNITS から決まる");

/// 文字の並びの順の、GUID のバイトの位置 (`None` は `-`)。
const ORDER: [Option<usize>; 20] = [
    Some(3), Some(2), Some(1), Some(0), None, Some(5), Some(4), None, Some(7), Some(6), None, Some(8), Some(9), None, Some(10), Some(11), Some(12), Some(13), Some(14), Some(15),
];

/// 十六進の一桁 `nibble` (下位の 4 ビット) の大文字。
///
/// # 契約
/// - 後: 0 から 9 は `0`-`9`、10 から 15 は `A`-`F` @kani(ole_guid_text_reads_back)
///
/// 篩型で絞らない: 上位のビットは見ない
#[flux_rs::spec(fn(u8) -> u16)]
fn hex_unit(nibble: u8) -> u16 {
    let low = u16::from(nibble & 0x0F);
    low.saturating_add(if low < 10 { 0x30 } else { 0x37 })
}

/// GUID `id` の波括弧の文字列と終わりの 0。
///
/// # 契約
/// - 後: `{8-4-4-4-12}` の大文字の十六進と終わりの 0。[`braced`] が元の `id` に読み戻す @test(sake::guests guidtext::the_default_host_matches_windows) @kani(ole_guid_text_reads_back)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[flux_rs::spec(fn(&Clsid) -> [u16; _])]
fn text_of(id: &Clsid) -> [u16; TEXT_UNITS] {
    let mut text = [0u16; TEXT_UNITS];
    let mut units = text.iter_mut();
    let mut push = |unit: u16| {
        if let Some(slot) = units.next() {
            *slot = unit;
        }
    };
    push(OPEN);
    for place in ORDER {
        match place.and_then(|at| id.get(at)) {
            Some(byte) => {
                push(hex_unit(byte >> 4));
                push(hex_unit(*byte));
            }
            None => push(DASH),
        }
    }
    push(CLOSE);
    text
}

/// GUID `id` の波括弧の文字列と終わりの 0 の、ゲストのメモリの並び。
///
/// # 契約
/// - 後: [`text_of`] の単位の下位のバイトから並べた 78 バイト @test(sake::guests guidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (写すだけ)
#[flux_rs::spec(fn(&Clsid) -> Vec<u8>)]
fn text_bytes(id: &Clsid) -> Vec<u8> {
    text_of(id).iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// GUID `id` の波括弧の無い小文字の文字列と終わりの 0 (rpcrt4 の UuidToString)。
///
/// # 契約
/// - 後: [`text_of`] の波括弧の中の 36 字の小文字と 0。[`plain_id`] が元の `id` に読み戻す @kani(ole_plain_text_reads_back) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[flux_rs::spec(fn(&Clsid) -> [u8; _])]
pub(in crate::win) fn plain_text(id: &Clsid) -> [u8; PLAIN_LEN + 1] {
    let braced = text_of(id);
    let mut text = [0u8; PLAIN_LEN + 1];
    for at in 0..PLAIN_LEN {
        if let (Some(slot), Some(unit)) = (text.get_mut(at), braced.get(at.saturating_add(1))) {
            let [low, _] = unit.to_le_bytes();
            *slot = low.to_ascii_lowercase();
        }
    }
    text
}

/// 波括弧の無い文字列 `text` (終わりの 0 を含まない) の GUID (rpcrt4 の UuidFromString)。
///
/// # 契約
/// - 拒む: `8-4-4-4-12` の 36 字の十六進でなければ `None`
/// - 後: 大文字と小文字を区別せずに読んだ GUID @kani(ole_plain_text_reads_back) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (長さを確かめる)
#[flux_rs::spec(fn(&[u16]) -> Option<Clsid>)]
pub(in crate::win) fn plain_id(text: &[u16]) -> Option<Clsid> {
    if text.len() != PLAIN_LEN {
        return None;
    }
    let mut units = [CLOSE; BRACED_LEN];
    *units.first_mut()? = OPEN;
    for (slot, unit) in units.iter_mut().skip(1).zip(text) {
        *slot = *unit;
    }
    let read = braced(&units);
    read.whole.then_some(read.id)
}

/// 入れ物の大きさ `capacity` (単位の数) に文字列が収まるか。
///
/// # 契約
/// - 後: 39 以上なら真 (負は偽) @kani(ole_guid_text_capacity)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32) -> bool)]
const fn holds_text(capacity: i32) -> bool {
    capacity >= TEXT_COUNT.cast_signed()
}

/// ゲストの `at` の GUID を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `Unsupported` (測っていない)
/// - 後: 16 バイトの GUID
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Clsid, End>)]
fn read_guid(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, at: u32) -> Result<Clsid, End> {
    abi::read_value::<Clsid>(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, Ole32Case::UnreadableGuid)
}

/// `StringFromGUID2(GUID, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない GUID、書けない入れ物は `Unsupported`
/// - 後: 大きさが 39 以上なら [`text_of`] を書いて 39、小さければ (負も) 何も書かず 0。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32, i32)) -> Result<Reply, End>)]
fn string_from_guid2(ctx: &mut Ctx<'_, '_, Ole32>, (id, out, capacity): (u32, u32, i32)) -> Result<Reply, End> {
    const API: &str = "StringFromGUID2";
    if !holds_text(capacity) {
        return Ok(Reply::Return(0));
    }
    let id = read_guid(ctx, API, id)?;
    write(ctx, API, out, &text_bytes(&id), TEXT_COUNT)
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn string_from_clsid(ctx: &mut Ctx<'_, '_, Ole32>, (id, out): (u32, u32)) -> Result<Reply, End> {
    allocated_text(ctx, "StringFromCLSID", id, out)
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn string_from_iid(ctx: &mut Ctx<'_, '_, Ole32>, (id, out): (u32, u32)) -> Result<Reply, End> {
    allocated_text(ctx, "StringFromIID", id, out)
}

/// 番地 `id` の GUID の文字列を作業の割り当て器のブロックに置き、その番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 読めない GUID、取れないブロック、書けない出力先は `Unsupported`
/// - 後: CoTaskMemFree で返せる 78 バイトのブロックに [`text_of`] を書いて S_OK。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Reply, End>)]
fn allocated_text(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, id: u32, out: u32) -> Result<Reply, End> {
    let id = read_guid(ctx, api, id)?;
    let block = super::needs::heap_alloc(ctx, TEXT_BYTES)?.ok_or(unsupported(api, Ole32Case::HeapExhausted))?;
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn iid_from_string(ctx: &mut Ctx<'_, '_, Ole32>, (text, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IIDFromString";
    if text == 0 {
        return write(ctx, API, out, &[0; 16], S_OK);
    }
    // 39 単位までに終わりの 0 が無ければ、38 単位より長い。
    let text = abi::read_wide(ctx.process(), ctx.env(), Va::new(text), TEXT_UNITS).or_unsupported(API, Ole32Case::UnreadableText)?;
    let Some(text) = text.filter(|text| text.units().len() == BRACED_LEN) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    if text.units().first() != Some(&OPEN) {
        return Ok(Reply::Return(CO_E_IIDSTRING));
    }
    let read = braced(text.units());
    let answer = if read.whole { S_OK } else { CO_E_IIDSTRING };
    write(ctx, API, out, read.id.get(..read.written).unwrap_or(&read.id), answer)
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn is_equal_guid(ctx: &mut Ctx<'_, '_, Ole32>, (left, right): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IsEqualGUID";
    let left = read_guid(ctx, API, left)?;
    let right = read_guid(ctx, API, right)?;
    Ok(Reply::Return(equality(&left, &right)))
}

/// 二つの GUID が同じかの BOOL。
///
/// # 契約
/// - 後: 16 バイトの全てが同じなら 1、一つでも違えば 0 @kani(ole_guid_equality)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Clsid, &Clsid) -> u32)]
pub(in crate::win) fn equality(left: &Clsid, right: &Clsid) -> u32 {
    u32::from(left == right)
}
