//! 値から BSTR を作る関数 (oleaut32 の `VarBstrCat`・`VarBstrFromBool`・`VarBstrFromR8`)。
//!
//! 全て Windows 実機 (guest/varbstr.golden) で測った。
//! - 答えの置き場所に前に在った BSTR は放さない。NULL の置き場所を確かめるのは VarBstrFromBool だけ。
//! - 数の綴りは [`VariantChangeType`](super::APIS) と同じで、旗で小数点が変わる ([`figure`])。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, HighHalf, LocaleNumber, LowHalf, VariantBool};
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::cases::Oleaut32Case;
use crate::answer::{E_INVALIDARG, S_OK, Stop, put, settled};
use crate::bstr;

use super::decimal::Precise;
use super::{Asked, TEXT, show};

use sake_variant::figure;

/// LOCALE_RETURN_GENITIVE_NAMES。
const GENITIVE: u32 = 0x1000_0000;

/// BSTR を作る関数。
pub static APIS: [Api; 3] = [
    api!(Oleaut32, "VarBstrCat", var_bstr_cat),
    api!(Oleaut32, "VarBstrFromBool", var_bstr_from_bool),
    api!(Oleaut32, "VarBstrFromR8", var_bstr_from_r8),
];

/// BSTR `left` と `right` の中身を繋いだ新しい BSTR を、置き場所 `to` へ置く。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY、触れられない番地は access violation の答え。kome の失敗なら `End`
/// - 後: バイトの長さの和の BSTR (NULL は空) @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, Va) -> Result<u32, Stop>)]
fn cat(ctx: &mut Ctx<'_, '_, Oleaut32>, left: u32, right: u32, to: Va) -> Result<u32, Stop> {
    const API: &str = "VarBstrCat";
    let mut contents = bstr::contents(ctx, API, left)?;
    contents.extend(bstr::contents(ctx, API, right)?);
    let made = bstr::made(ctx, API, contents)?;
    put(ctx, to, &made.to_le_bytes())?;
    Ok(S_OK)
}

/// 綴り `text` の新しい BSTR を、置き場所 `to` へ置く。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY、触れられない番地は access violation の答え。kome の失敗なら `End`
/// - 後: 置いて S_OK @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, &str, Va) -> Result<u32, Stop>)]
fn place(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, text: &str, to: Va) -> Result<u32, Stop> {
    let made = bstr::made(ctx, api, text.encode_utf16().flat_map(u16::to_le_bytes).collect())?;
    put(ctx, to, &made.to_le_bytes())?;
    Ok(S_OK)
}

/// 倍精度の数 `value` の、旗 `flags` での綴りの新しい BSTR を、置き場所 `to` へ置く。
///
/// # 契約
/// - 拒む: 測っていないロケールと旗は `Unsupported`、[`place`] の拒むもの
/// - 後: [`figure::styled`] の綴り @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, f64, (u32, u32), Va) -> Result<u32, Stop>)]
fn spell(ctx: &mut Ctx<'_, '_, Oleaut32>, value: f64, (locale, flags): (u32, u32), to: Va) -> Result<u32, Stop> {
    const API: &str = "VarBstrFromR8";
    let locale = super::locale(ctx, API, Asked { kind: TEXT, flags: 0, locale })?;
    if flags & GENITIVE != 0 {
        return Err(unsupported(API, Oleaut32Case::GenitiveFlag).into());
    }
    place(ctx, API, &figure::styled(&show::real(value, Precise::Fifteen), locale, flags), to)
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn var_bstr_cat(ctx: &mut Ctx<'_, '_, Oleaut32>, (left, right, to): (Va, Va, Va)) -> Result<Reply, End> {
    let done = cat(ctx, left.get(), right.get(), to);
    settled(done)
}

/// `VarBstrFromBool(値, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 置き場所が NULL なら最後のエラーを変えずに E_INVALIDARG。他は、ロケールと旗によらず、値の下の 16 ビットが 0 なら False、他は True @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (VariantBool, LocaleNumber, Flags, Va)) -> Result<Reply, End>)]
fn var_bstr_from_bool(ctx: &mut Ctx<'_, '_, Oleaut32>, (value, _locale, _flags, to): (VariantBool, LocaleNumber, Flags, Va)) -> Result<Reply, End> {
    if to.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let done = place(ctx, "VarBstrFromBool", figure::truth(value.0), to);
    settled(done)
}

/// `VarBstrFromR8(値の二語, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 拒む: 測っていないロケールと旗は `Unsupported`、kome の失敗なら `End`
/// - 後: [`spell`] @test(sake::guests varbstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (LowHalf, HighHalf, LocaleNumber, Flags, Va)) -> Result<Reply, End>)]
fn var_bstr_from_r8(ctx: &mut Ctx<'_, '_, Oleaut32>, (low, high, locale, flags, to): (LowHalf, HighHalf, LocaleNumber, Flags, Va)) -> Result<Reply, End> {
    let value = f64::from_bits(u64::from(high.0) << 32 | u64::from(low.0));
    let done = spell(ctx, value, (locale.0, flags.0), to);
    settled(done)
}
