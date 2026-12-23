//! 値から BSTR を作る関数 (oleaut32 の `VarBstrCat`・`VarBstrFromBool`・`VarBstrFromR8`)。
//!
//! 全て Windows 実機 (guest/varbstr.golden) で測った。
//! - 答えの置き場所に前に在った BSTR は放さない。置き場所が NULL なら E_INVALIDARG で、最後のエラーは変えない。
//! - 数と真偽の値の綴りは、[`VariantChangeType`](super::APIS) の文字列と同じ。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;
use crate::win::oleaut32::answer::{E_INVALIDARG, S_OK, Stop, failed, put, settled};
use crate::win::oleaut32::bstr;

use super::amount::Kind;
use super::{Asked, Content, TEXT, value};

/// BSTR を作る関数。
pub static APIS: [Api; 3] = [
    api!(Oleaut32, "VarBstrCat", var_bstr_cat),
    api!(Oleaut32, "VarBstrFromBool", var_bstr_from_bool),
    api!(Oleaut32, "VarBstrFromR8", var_bstr_from_r8),
];

/// BSTR `left` と `right` の中身を繋いだ新しい BSTR を、置き場所 `to` へ置く。
///
/// # 契約
/// - 拒む: 置き場所が NULL なら E_INVALIDARG、取れなければ E_OUTOFMEMORY、触れられない番地は access violation の答え。kome の失敗なら `End`
/// - 後: バイトの長さの和の BSTR (NULL は空) @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, u32) -> Result<u32, Stop>)]
fn cat(ctx: &mut Ctx<'_, '_, Oleaut32>, left: u32, right: u32, to: u32) -> Result<u32, Stop> {
    const API: &str = "VarBstrCat";
    if to == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let mut contents = bstr::contents(ctx, API, left)?;
    contents.extend(bstr::contents(ctx, API, right)?);
    let made = bstr::made(ctx, API, contents)?;
    put(ctx, Va::new(to), &made.to_le_bytes())?;
    Ok(S_OK)
}

/// 種類 `kind` の値 `bits` の綴りの新しい BSTR を、置き場所 `to` へ置く。
///
/// # 契約
/// - 拒む: 置き場所が NULL なら E_INVALIDARG、[`value`] の拒むもの、触れられない番地は access violation の答え。kome の失敗なら `End`
/// - 後: [`value`] の文字列 @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, (Kind, u64), (u32, u32), u32) -> Result<u32, Stop>)]
fn spell(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, (kind, bits): (Kind, u64), (locale, flags): (u32, u32), to: u32) -> Result<u32, Stop> {
    if to == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let [low, high, ..] = flags.to_le_bytes();
    let asked = Asked { kind: TEXT, flags: u16::from_le_bytes([low, high]), locale };
    let [_, _, made, _] = value(ctx, api, Content::Bits(kind, bits), TEXT, asked)?;
    put(ctx, Va::new(to), &made.to_le_bytes())?;
    Ok(S_OK)
}

/// `VarBstrCat(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 読めない中身と kome の失敗なら `End`
/// - 後: [`cat`] @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_bstr_cat(ctx: &mut Ctx<'_, '_, Oleaut32>, (left, right, to): (u32, u32, u32)) -> Result<Reply, End> {
    let done = cat(ctx, left, right, to);
    settled(done)
}

/// `VarBstrFromBool(値, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 拒む: 測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 値の下の 16 ビットの [`spell`] @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn var_bstr_from_bool(ctx: &mut Ctx<'_, '_, Oleaut32>, (value, locale, flags, to): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let done = spell(ctx, "VarBstrFromBool", (Kind::Truth, u64::from(value)), (locale, flags), to);
    settled(done)
}

/// `VarBstrFromR8(値の二語, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 拒む: 測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 倍精度の数の [`spell`] @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn var_bstr_from_r8(ctx: &mut Ctx<'_, '_, Oleaut32>, (low, high, locale, flags, to): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let bits = u64::from(high) << 32 | u64::from(low);
    let done = spell(ctx, "VarBstrFromR8", (Kind::Double, bits), (locale, flags), to);
    settled(done)
}
