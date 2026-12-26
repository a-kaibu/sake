//! IDWriteTextFormat から IDWriteTextFormat3 の、性質を据える・読む方法。値の範囲は [`super::format`] が決める。

use kome::Resource;

use sake_dwrite_core::shelf::bytes;
use super::api::{E_INVALIDARG, answered};
use super::cases::DwriteCase;
use super::format::{Choice, Copy, Format, Shown, Spacing, Trimming, copy};
use super::held::{kind_at, referenced};
use super::object::Kind;
use super::{Dwrite, real};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, DataLength, EnumNumber, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::ole32::com::S_OK;

/// 入れ物が足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
pub(super) const SHORT_BUFFER: u32 = 0x8007_007A;

/// ポインタ `this` の形式。レイアウトは自分の全体の形式。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 形式を貸す @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn format<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Format, End> {
    let kind = kind_at(ctx, api, this)?;
    if let Kind::Format(format) = kind {
        return Ok(format);
    }
    let Kind::Layout(layout) = kind else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(&layout.format)
}

/// ポインタ `this` の形式 (レイアウトは自分の全体の形式) を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 形式を貸す @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<&mut Format, End>)]
fn format_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a mut Format, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Kind::Format(format)) => Ok(format),
        Some(Kind::Layout(layout)) => {
            layout.measured = None;
            Ok(&mut layout.format)
        }
        _ => Err(unsupported(api, DwriteCase::NotObject)),
    }
}

/// 受けたかの答え。
///
/// # 契約
/// - 後: 受けたなら S_OK、他は E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwformat::the_default_host_matches_windows)
pub(super) const fn taken(accepted: bool) -> Reply {
    Reply::Return(if accepted { S_OK } else { E_INVALIDARG })
}

/// 性質 `choice` を据える。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 受ける値なら据えて S_OK、他は何も変えずに E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32), Choice) -> Result<Reply, End>)]
fn choose(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, value): (u32, u32), choice: Choice) -> Result<Reply, End> {
    Ok(taken(format_mut(ctx, api, this)?.choices.set(choice, value)))
}

/// 性質 `choice` の値。
///
/// # 契約
/// - 拒む: 形式のポインタでなければ `End`
/// - 後: 今の値 @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn chosen(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, choice: Choice) -> Result<Reply, End> {
    Ok(Reply::Return(format(ctx, api, this)?.choices.get(choice)))
}

/// 四バイトの語の並びをゲストの `out` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: `words` を順に書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と語はどの値でも (書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (32 ビットの空間全体)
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
///
/// 篩型で絞らない: 長さはどの値でも (範囲を確かめる)
pub(super) fn measured(length: usize) -> Result<u32, End> {
    u32::try_from(length).map_err(|_| sake::win::state("名前の長さ"))
}

/// 名前 `units` を `size` 単位の入れ物 `out` へ写す。
///
/// # 契約
/// - 拒む: 大きさが 0 でも、入れ物が NULL なら `End`。書けなければ access violation
/// - 後: 入れば終わりの 0 まで書いて S_OK。足りなければ `size` - 1 単位と 0 を書いて (0 なら何も書かずに) HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。大きさが 0x7FFFFFFF を超えれば 0 だけを書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Vec<u16>, (Va, u32)) -> Result<Reply, End>)]
pub(super) fn name_written(ctx: &mut Ctx<'_, '_, Dwrite>, mut units: Vec<u16>, (out, size): (Va, u32)) -> Result<Reply, End> {
    let length = measured(units.len())?;
    let result = match copy(length, size) {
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

/// IDWriteTextFormat::SetTextAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら行の中の揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_text_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetTextAlignment", (this.0, value.0), Choice::Text)
}

/// IDWriteTextFormat::GetTextAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 行の中の揃え @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_text_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetTextAlignment", this.0, Choice::Text)
}

/// IDWriteTextFormat::SetParagraphAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら段落の揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_paragraph_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetParagraphAlignment", (this.0, value.0), Choice::Paragraph)
}

/// IDWriteTextFormat::GetParagraphAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 段落の揃え @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_paragraph_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetParagraphAlignment", this.0, Choice::Paragraph)
}

/// IDWriteTextFormat::SetWordWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら折り返しを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_word_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetWordWrapping", (this.0, value.0), Choice::Wrapping)
}

/// IDWriteTextFormat::GetWordWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 折り返し @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_word_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetWordWrapping", this.0, Choice::Wrapping)
}

/// IDWriteTextFormat::SetReadingDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら読む向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_reading_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetReadingDirection", (this.0, value.0), Choice::Reading)
}

/// IDWriteTextFormat::GetReadingDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 読む向き @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_reading_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetReadingDirection", this.0, Choice::Reading)
}

/// IDWriteTextFormat::SetFlowDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら行の進む向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_flow_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetFlowDirection", (this.0, value.0), Choice::Flow)
}

/// IDWriteTextFormat::GetFlowDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 行の進む向き @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_flow_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetFlowDirection", this.0, Choice::Flow)
}

/// IDWriteTextFormat::SetVerticalGlyphOrientation。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら縦書きの字の向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_vertical_glyph_orientation(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetVerticalGlyphOrientation", (this.0, value.0), Choice::Vertical)
}

/// IDWriteTextFormat::GetVerticalGlyphOrientation。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 縦書きの字の向き @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_vertical_glyph_orientation(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetVerticalGlyphOrientation", this.0, Choice::Vertical)
}

/// IDWriteTextFormat::SetLastLineWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら最後の行を折り返すかを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_last_line_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, Bool32)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetLastLineWrapping", (this.0, value.0), Choice::LastLine)
}

/// IDWriteTextFormat::GetLastLineWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 最後の行を折り返すか @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_last_line_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetLastLineWrapping", this.0, Choice::LastLine)
}

/// IDWriteTextFormat::SetOpticalAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら光学的な揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_optical_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetOpticalAlignment", (this.0, value.0), Choice::Optical)
}

/// IDWriteTextFormat::GetOpticalAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 光学的な揃え @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_optical_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetOpticalAlignment", this.0, Choice::Optical)
}

/// IDWriteTextFormat::SetAutomaticFontAxes。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら自動で決める軸を据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_automatic_font_axes(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, Bool32)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetAutomaticFontAxes", (this.0, value.0), Choice::Axes)
}

/// IDWriteTextFormat::GetAutomaticFontAxes。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 自動で決める軸 @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_automatic_font_axes(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetAutomaticFontAxes", this.0, Choice::Axes)
}

/// IDWriteTextFormat::SetIncrementalTabStop。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 0 より大きければタブの幅を据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_incremental_tab_stop(ctx: &mut Ctx<'_, '_, Dwrite>, (this, width): (ComObject, SingleBits)) -> Result<Reply, End> {
    let format = format_mut(ctx, "IDWriteTextFormat::SetIncrementalTabStop", this.0)?;
    let accepted = real::positive(width.0);
    if accepted {
        format.tab = width.0;
    }
    Ok(taken(accepted))
}

/// IDWriteTextFormat::GetIncrementalTabStop。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: タブの幅 (小数) @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_incremental_tab_stop(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetIncrementalTabStop", this.0)?.shown(Shown::Tab))
}

/// IDWriteTextFormat::GetFontWeight。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 太さ @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontWeight", this.0)?.shown(Shown::Weight))
}

/// IDWriteTextFormat::GetFontStyle。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 傾き @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontStyle", this.0)?.shown(Shown::Style))
}

/// IDWriteTextFormat::GetFontStretch。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 幅 @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontStretch", this.0)?.shown(Shown::Stretch))
}

/// IDWriteTextFormat::GetFontSize。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 大きさ (小数) @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontSize", this.0)?.shown(Shown::Size))
}

/// IDWriteTextFormat::GetFontFamilyNameLength。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: ファミリーの名前 (渡されたまま)の、終わりの 0 を含めない長さ @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_family_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(format(ctx, "IDWriteTextFormat::GetFontFamilyNameLength", this.0)?.family.len()).map(Reply::Return)
}

/// IDWriteTextFormat::GetFontFamilyName。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。写し先が NULL なら `End`、書けなければ access violation
/// - 後: ファミリーの名前 (渡されたまま)を [`name`] で写す @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetFontFamilyName";
    let units = format(ctx, API, this.0)?.family.clone();
    name(ctx, API, units, (out, size.0))
}

/// IDWriteTextFormat::GetLocaleNameLength。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 地域の名前 (英字は小文字)の、終わりの 0 を含めない長さ @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_locale_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(format(ctx, "IDWriteTextFormat::GetLocaleNameLength", this.0)?.locale.len()).map(Reply::Return)
}

/// IDWriteTextFormat::GetLocaleName。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。写し先が NULL なら `End`、書けなければ access violation
/// - 後: 地域の名前 (英字は小文字)を [`name`] で写す @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetLocaleName";
    let units = format(ctx, API, this.0)?.locale.clone();
    name(ctx, API, units, (out, size.0))
}

/// IDWriteTextFormat::SetTrimming。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。切り方を読めなければ access violation。印の仮想関数の表を読めなければ access violation
/// - 後: 受ける切り方なら印と共に据えて、新しい印の AddRef と前の印の Release を呼んで S_OK。NULL の切り方と受けない切り方は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_trimming(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options, sign): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::SetTrimming";
    format(ctx, API, this.0)?;
    if options.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = match ctx.read_or_raise::<[u32; 3]>(options)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let trimming = Trimming::of(words);
    if !trimming.accepted() {
        return Ok(taken(false));
    }
    let format = format_mut(ctx, API, this.0)?;
    format.trimming = trimming;
    let old = core::mem::replace(&mut format.sign, sign.0);
    let held = (sign.0 != 0).then_some(Method::add_ref(sign.0));
    let dropped = (old != 0).then_some(Method::release(old));
    methods(ctx, held.into_iter().chain(dropped).collect(), S_OK)
}

/// IDWriteTextFormat::GetTrimming。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 切り方の三つの語と、切った印 (参照を一つ増やしたもの。無ければ NULL) を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_trimming(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options, sign): (ComObject, Va, Va)) -> Result<Reply, End> {
    let shape = format(ctx, "IDWriteTextFormat::GetTrimming", this.0)?;
    let (words, object) = (shape.trimming.words(), shape.sign);
    if let Err(reply) = ctx.write_or_raise(options, &words.map(u32::to_le_bytes).concat())? {
        return Ok(reply);
    }
    let reply = given(ctx, sign, &[object])?;
    if object != 0 && matches!(reply, Reply::Return(S_OK)) { methods(ctx, vec![Method::add_ref(object)], S_OK) } else { Ok(reply) }
}

/// 行の間隔を据える。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける間隔なら据えて S_OK、他は何も変えずに E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Spacing) -> Result<Reply, End>)]
fn space(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, spacing: Spacing) -> Result<Reply, End> {
    let format = format_mut(ctx, api, this)?;
    let accepted = spacing.accepted();
    if accepted {
        format.spacing = spacing;
    }
    Ok(taken(accepted))
}

/// IDWriteTextFormat::SetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら、前に置く割合とフォントの間隔の使い方を 0 にして据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_line_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, method, height, baseline): (ComObject, EnumNumber, SingleBits, SingleBits)) -> Result<Reply, End> {
    space(ctx, "IDWriteTextFormat::SetLineSpacing", this.0, Spacing::of([method.0, height.0, baseline.0, 0, 0]))
}

/// IDWriteTextFormat::GetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 決め方・高さ・基線を順に書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, method, height, baseline): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let [first, second, third, ..] = format(ctx, "IDWriteTextFormat::GetLineSpacing", this.0)?.spacing.words();
    for (out, word) in [(method, first), (height, second), (baseline, third)] {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextFormat2::SetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。読めなければ access violation
/// - 後: 受ける五つの値なら据えて S_OK。NULL と受けない値は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_line_spacing_2(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat2::SetLineSpacing";
    format(ctx, API, this.0)?;
    if options.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match ctx.read_or_raise::<[u32; 5]>(options)? {
        Ok(words) => space(ctx, API, this.0, Spacing::of(words)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteTextFormat2::GetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 五つの値を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_spacing_2(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options): (ComObject, Va)) -> Result<Reply, End> {
    let words = format(ctx, "IDWriteTextFormat2::GetLineSpacing", this.0)?.spacing.words();
    given(ctx, options, &words)
}

/// IDWriteTextFormat::SetFontFallback。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。NULL でない代わりのフォントなら `End`
/// - 後: NULL (機械の代わりのフォント) を据えて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, fallback): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::SetFontFallback";
    format(ctx, API, this.0)?;
    if fallback.0 != 0 {
        return Err(unsupported(API, DwriteCase::GuestFallback));
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextFormat::GetFontCollection。
///
/// # 契約
/// - 拒む: 形式でないポインタか、ゲストが集まりを多く放して忘れていれば `End`。書けなければ access violation
/// - 後: 作ったときに持った集まりの参照を一つ増やしてから書いて S_OK (書けなくても参照は増えたまま) @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetFontCollection";
    let collection = format(ctx, API, this.0)?.collection;
    referenced(ctx, API, collection)?;
    answered(ctx, out, collection)
}

/// IDWriteTextFormat::GetFontFallback。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: NULL (機械の代わりのフォント) を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    format(ctx, "IDWriteTextFormat::GetFontFallback", this.0)?;
    given(ctx, out, &[0])
}

/// IDWriteTextFormat::GetFontAxisValueCount。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 据えた軸の値の数 (CreateTextFormat の形式は 0) @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_axis_value_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    format(ctx, "IDWriteTextFormat::GetFontAxisValueCount", this.0)?;
    Ok(Reply::Return(0))
}
