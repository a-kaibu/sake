//! 数の文字列を分ける `VarParseNumFromStr`。読み方は [`sake_variant::parse`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Flags, LocaleNumber};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::abi::{self, Guest};
use sake_variant::Refused;
use sake_variant::parse::{Parsed, parse};

use crate::Oleaut32;
use crate::answer::{DISP_E_OVERFLOW, DISP_E_TYPEMISMATCH, E_INVALIDARG, S_OK, Stop, after, failed, put, settled, word_at};
use crate::cases::Oleaut32Case;
use sake::win::api::unsupported;
use crate::variant::change::locale;

/// 数の文字列を分ける関数。
pub static APIS: [Api; 1] = [api!(Oleaut32, "VarParseNumFromStr", var_parse_num_from_str)];

/// `VarParseNumFromStr(文字列, ロケール, 旗, NUMPARSE, 桁の入れ物)`。
///
/// # 契約
/// - 拒む: NUMPARSE か桁の入れ物が NULL なら E_INVALIDARG。測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: [`read`] @test(sake::guests varparse::the_default_host_matches_windows) @test(sake::guests varparseedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, LocaleNumber, Flags, Va, Va)) -> Result<Reply, End>)]
fn var_parse_num_from_str(ctx: &mut Ctx<'_, '_, Oleaut32>, (text, lcid, _, numbers, digits): (Va, LocaleNumber, Flags, Va, Va)) -> Result<Reply, End> {
    let done = read(ctx, text.get(), lcid.0, numbers.get(), digits.get());
    settled(done)
}

/// 文字列を読んで、NUMPARSE の欄と桁を書く。
///
/// # 契約
/// - 拒む: 数の書き方でなければ DISP_E_TYPEMISMATCH、指数が大きすぎれば DISP_E_OVERFLOW
/// - 後: NULL の文字列は欄を 0 にする。十進として読んだ時だけ最後のエラーを 0 にする @test(sake::guests varparsefail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書く途中で止まる
///
/// 篩型で絞らない: 番地とロケールの番号はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, u32, u32) -> Result<u32, Stop>)]
fn read(ctx: &mut Ctx<'_, '_, Oleaut32>, text: u32, lcid: u32, numbers: u32, digits: u32) -> Result<u32, Stop> {
    const API: &str = "VarParseNumFromStr";
    if numbers == 0 || digits == 0 {
        return Err(failed(E_INVALIDARG));
    }
    // NUMPARSE は cDig・dwInFlags・dwOutFlags・cchUsed・nBaseShift・nPwr10 の順。
    let room = word_at(ctx, numbers)?;
    let allowed = word_at(ctx, numbers.wrapping_add(4))?;
    if text == 0 {
        fields(ctx, numbers, 0, [0; 4])?;
        return Err(failed(DISP_E_TYPEMISMATCH));
    }
    let units = abi::read_wide(ctx.process(), ctx.env(), Va::new(text), usize::MAX).or_unsupported(API, Oleaut32Case::BstrUnreadable)?;
    let Some(units) = units else { return Err(unsupported(API, Oleaut32Case::BstrUnreadable).into()) };
    let units = units.into_units();
    let locale = locale(ctx, API, lcid)?;
    let Parsed { verdict, digits: written, count, flags, used, shift, power, radix } = parse(&units, locale, sake_variant::parse::Limits { allowed, room });
    if !radix {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    put(ctx, Va::new(digits), &written)?;
    fields(ctx, numbers, count, [flags, used, shift, power.cast_unsigned()])?;
    match verdict {
        Ok(()) => Ok(S_OK),
        Err(Refused::Overflow) => Err(failed(DISP_E_OVERFLOW)),
        Err(_) => Err(failed(DISP_E_TYPEMISMATCH)),
    }
}

/// NUMPARSE の cDig と、dwOutFlags からの四つの欄を書く。
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, [u32; 4]) -> Result<(), Stop>)]
fn fields(ctx: &mut Ctx<'_, '_, Oleaut32>, numbers: u32, count: u32, rest: [u32; 4]) -> Result<(), Stop> {
    put(ctx, Va::new(numbers), &count.to_le_bytes())?;
    let bytes: Vec<u8> = rest.iter().flat_map(|value| value.to_le_bytes()).collect();
    put(ctx, after(numbers, 8), &bytes)
}
