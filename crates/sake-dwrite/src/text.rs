//! IDWriteTextFormat から IDWriteTextFormat3 の、性質を据える・読む方法。値の範囲は [`super::format`] が決める。

use kome::Resource;

use sake_dwrite_core::shelf::bytes;
use super::api::E_INVALIDARG;
use super::cases::DwriteCase;
use super::format::{Copy, Format, Formats, Room, Table, copy};
use super::object::Kind;
use super::Dwrite;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

mod properties;

pub(super) use properties::{get_font_axis_value_count, get_font_collection, get_font_fallback, get_font_family_name, get_font_family_name_length, get_line_spacing, get_line_spacing_2, get_locale_name, get_locale_name_length, get_trimming, set_font_fallback, set_line_spacing, set_line_spacing_2, set_trimming};

/// 入れ物が足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
pub(super) const SHORT_BUFFER: u32 = 0x8007_007A;

impl Table for Dwrite {
    fn format(&self, ComObject(this): ComObject) -> Option<&Format> {
        let kind = self.objects.kind_ref(this)?;
        if let Kind::Format(format) = kind {
            return Some(format);
        }
        if let Kind::Layout(layout) = kind { Some(&layout.format) } else { None }
    }

    fn format_mut(&mut self, ComObject(this): ComObject) -> Option<&mut Format> {
        match self.objects.kind_mut(this)? {
            Kind::Format(format) => Some(format),
            Kind::Layout(layout) => {
                layout.measured = None;
                Some(&mut layout.format)
            }
            Kind::Factory(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表。
pub(super) fn formats<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Formats<'a> {
    Formats(ctx.dll_mut())
}

/// ポインタ `this` の形式。レイアウトは自分の全体の形式。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 形式を貸す @test(sake::guests dwformat::the_default_host_matches_windows)
fn format<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Format, End> {
    ctx.dll().format(ComObject(this)).ok_or(unsupported(api, DwriteCase::NotObject))
}

/// ポインタ `this` の形式 (レイアウトは自分の全体の形式) を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 形式を貸す @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<&mut Format, End>)]
fn format_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a mut Format, End> {
    ctx.dll_mut().format_mut(ComObject(this)).ok_or(unsupported(api, DwriteCase::NotObject))
}

/// 受けたかの答え。
///
/// # 契約
/// - 後: 受けたなら S_OK、他は E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwformat::the_default_host_matches_windows)
pub(super) const fn taken(accepted: bool) -> Reply {
    Reply::Return(if accepted { S_OK } else { E_INVALIDARG })
}

/// 四バイトの語の並びをゲストの `out` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: `words` を順に書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, &[u32]) -> Result<Reply, End>)]
pub(super) fn given(ctx: &mut Ctx<'_, '_, Dwrite>, out: Va, words: &[u32]) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>().as_slice())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// ゲストの `at` から、一つ `each` バイトの要素を `count` 個読む。
///
/// # 契約
/// - 拒む: 大きさがホストの番地に収まらなければ `Limit`
/// - 後: バイト列。読めなければ access violation の答え @test(sake::guests dwface::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, (u32, usize)) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn read_items(ctx: &mut Ctx<'_, '_, Dwrite>, at: Va, (count, each): (u32, usize)) -> Result<Result<Vec<u8>, Reply>, End> {
    let size = bytes(count, each).ok_or(End::Limit(Resource::BackingBytes))?;
    let (process, place) = (ctx.process(), ctx.at());
    abi::read_vec(process, ctx.env(), at, size).or_raise(place)
}

/// 名前の単位の数を、ゲストの 32 ビットの数で。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反 (ゲストの 32 ビットの空間から読む名前は収まる)
/// - 後: 同じ数 @kani(dwrite_name_lengths) @test(sake::guests dwformat::the_default_host_matches_windows)
pub(super) fn measured(length: usize) -> Result<u32, End> {
    u32::try_from(length).map_err(|_| sake::win::state("名前の長さ"))
}

/// 名前 `units` を `size` 単位の入れ物 `out` へ写す。
///
/// # 契約
/// - 拒む: 大きさが 0 でも、入れ物が NULL なら `End`。書けなければ access violation
/// - 後: 入れば終わりの 0 まで書いて S_OK。足りなければ `size` - 1 単位と 0 を書いて (0 なら何も書かずに) HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。大きさが 0x7FFFFFFF を超えれば 0 だけを書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, Vec<u16>, (Va, u32)) -> Result<Reply, End>)]
pub(super) fn name(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, units: Vec<u16>, (out, size): (Va, u32)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Err(unsupported(api, DwriteCase::NullNameBuffer));
    }
    name_written(ctx, units, (out, size))
}

/// 名前 `units` を `size` 単位の入れ物 `out` へ写す。NULL の入れ物も書けない番地として扱う。
///
/// # 契約
/// - 拒む: 名前の長さが 32 ビットを超えれば `End`。書けなければ access violation
/// - 後: 入れば終わりの 0 まで書いて S_OK。足りなければ `size` - 1 単位と 0 を書いて (0 なら何も書かずに) HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。大きさが 0x7FFFFFFF を超えれば 0 だけを書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Vec<u16>, (Va, u32)) -> Result<Reply, End>)]
pub(super) fn name_written(ctx: &mut Ctx<'_, '_, Dwrite>, mut units: Vec<u16>, (out, size): (Va, u32)) -> Result<Reply, End> {
    let length = measured(units.len())?;
    let result = match copy(length, Room(size)) {
        Copy::Nothing => return Ok(Reply::Return(SHORT_BUFFER)),
        Copy::TooLarge => {
            units.clear();
            E_INVALIDARG
        }
        Copy::Part(count) => {
            units.truncate(usize::try_from(count).map_err(|_| sake::win::state("名前の長さ"))?);
            SHORT_BUFFER
        }
        Copy::Whole => S_OK,
    };
    units.push(0);
    Ok(match ctx.write_or_raise(out, &le_bytes(&units))? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}
