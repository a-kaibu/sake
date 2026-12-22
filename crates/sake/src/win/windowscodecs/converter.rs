//! 画素の形式の変換器 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 初期化は一度だけ。引数の形を断ったときだけやり直せて、その後で断ると、源の参照を二つ持ったまま使えない物になる。
//! - 変換の表 (一番近い色) は初期化のときに決まり、源の画素・大きさ・解像度は後から読む。
//! - 源と同じ形式への変換は、ディザもしきい値もパレットも見ずに源をそのまま渡す。

use sake_image::{Conversion, Format, Palette, Refused};

use super::{Listed, Windowscodecs};
use super::cases::WindowscodecsCase;
use super::factory::{format_at, known_at, looked_up};
use super::objects::{Halt, Object, add_ref, given, object, object_mut, palette_at, query_interface, release, retain, settled, write};
use super::palette::predefined_of;
use super::rules::{Kind, Refusal};
use super::source::{self, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::{Interface, Slot};

/// IWICFormatConverter。並びは wincodec.h の宣言の順。
pub static IWICFORMATCONVERTER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICFormatConverter",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::Initialize", initialize)),
        Slot::Api(api!(Windowscodecs, "IWICFormatConverter::CanConvert", can_convert)),
    ],
};

/// 変換器の状態。
#[derive(Debug)]
pub(in crate::win) enum Converter {
    /// 初期化の前。
    New,
    /// 初期化していない源を断った後 (その源の参照を一つ持つ)。もう一度初期化でき、そのとき古い参照は減らさない。
    Refused(u32),
    /// 源を決めた後で初期化を断った (源の参照を二つ持つ)。
    Broken(u32),
    /// 初期化した。
    Ready(Ready),
}

/// CopyPalette の答え。
#[derive(Clone, Debug)]
pub(super) enum Shown {
    /// 持たない。
    None,
    /// 源のパレット。
    Source(u32),
    /// 渡されたパレットの物 (参照を一つ持ち、後の書き換えも見える)。
    Given(u32),
    /// 自分のパレット。
    Own(Palette),
}

/// 初期化した変換器。
#[derive(Debug)]
pub(in crate::win) struct Ready {
    /// 源。
    pub(super) source: u32,
    /// 源の種類。
    kind: Kind,
    /// 変換。
    pub(super) conversion: Box<Conversion>,
    /// CopyPalette の答え。
    pub(super) palette: Shown,
}

impl Converter {
    /// 初期化した中身。
    ///
    /// # 契約
    /// - 拒む: 初期化していないか、初期化を断った後なら `WrongState`
    /// - 後: 初期化した中身を貸す @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    #[flux_rs::spec(fn(&Self) -> Result<&Ready, Refusal>)]
    pub(super) const fn ready(&self) -> Result<&Ready, Refusal> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::Broken(_) => Err(Refusal::WrongState),
            Converter::Ready(ready) => Ok(ready),
        }
    }

    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源への参照を、初期化していない源を断った後は一つ、使えなくなった後は二つ、他は [`Kind::converter_holds`] の数と、渡されたパレットへの参照 @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            Converter::New => Vec::new(),
            Converter::Refused(source) => vec![*source],
            Converter::Broken(source) => vec![*source; 2],
            Converter::Ready(ready) => {
                let converts = ready.conversion.from() != ready.conversion.to();
                let mut held = vec![ready.source; ready.kind.converter_holds(converts)];
                if let Shown::Given(palette) = ready.palette {
                    held.push(palette);
                }
                held
            }
        }
    }
}

/// Initialize の、形式の他の引数。
#[derive(Clone, Copy, Debug)]
struct Asked {
    /// WICBitmapDitherType。
    dither: u32,
    /// パレットの物 (NULL なら 0)。
    palette: u32,
    /// 透明度のしきい値。
    threshold: f64,
    /// WICBitmapPaletteType。
    kind: u32,
}

/// IWICFormatConverter::Initialize。
///
/// # 契約
/// - 拒む: 変換器でない物、WIC の物でない源とパレットなら `End`。扱わない変換は `CmykConversion`・`DitheredConversion`・`AlphaThreshold`・`OptimalPalette` で止まる
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL と 0〜100 でないしきい値は E_INVALIDARG で、変換器は前のまま。初期化していない源はその源の答えで、その源の参照を一つ持つが、もう一度初期化できる (前に断った源の参照は減らさない)。その後の拒み (知らない形式・範囲の外のディザかパレットの種類・要るパレットが無い) は変換器を使えなくする。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, Va, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, format, dither, palette, low, high, kind): (u32, u32, Va, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let threshold = f64::from_bits(u64::from(low) | u64::from(high).wrapping_shl(32));
    settled(initialized(ctx, this, under, format, Asked { dither, palette, threshold, kind }))
}

/// [`initialize`] の中身。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの
/// - 後: 変換器は初期化した @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Va, Asked) -> Result<(), Halt>)]
fn initialized(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, format: Va, asked: Asked) -> Result<(), Halt> {
    const API: &str = "IWICFormatConverter::Initialize";
    match object(ctx, API, this)? {
        Object::Converter(Converter::New | Converter::Refused(_)) => {}
        Object::Converter(Converter::Broken(_) | Converter::Ready(_)) => return Err(Refusal::WrongState.into()),
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) => {
            return Err(unsupported(API, WindowscodecsCase::NotWicObject).into());
        }
    }
    given(Va::new(under))?;
    if !(0.0..=100.0).contains(&asked.threshold) {
        return Err(Refusal::InvalidArgument.into());
    }
    if let Err(refused) = source::outside(ctx, API, under) {
        if matches!(refused, Halt::Answer(_)) {
            retain(ctx, API, under)?;
            *object_mut(ctx, API, this)? = Object::Converter(Converter::Refused(under));
        }
        return Err(refused);
    }
    let next = match prepared(ctx, API, under, format, asked) {
        Ok(ready) => Converter::Ready(ready),
        Err(Halt::End(end)) => return Err(end.into()),
        Err(refused @ Halt::Answer(_)) => {
            let broken = Converter::Broken(under);
            for held in broken.holds() {
                retain(ctx, API, held)?;
            }
            *object_mut(ctx, API, this)? = Object::Converter(broken);
            return Err(refused);
        }
    };
    for held in next.holds() {
        retain(ctx, API, held)?;
    }
    *object_mut(ctx, API, this)? = Object::Converter(next);
    Ok(())
}

/// 源から形式 `format` への変換を用意する。
///
/// # 契約
/// - 拒む: 知らない形式は `ComponentNotFound`、範囲の外のディザかパレットの種類は `InvalidArgument`、パレットの無い索引の源は `PaletteUnavailable`、索引の形式へのパレットの拒みは [`chosen`]
/// - 後: 変換と CopyPalette の答え @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, Asked) -> Result<Ready, Halt>)]
fn prepared(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, format: Va, asked: Asked) -> Result<Ready, Halt> {
    let to = format_at(ctx, api, format)?;
    let from = source::facts(ctx, api, under)?.format;
    let kind = object(ctx, api, under)?.kind();
    if from == to {
        return Ok(Ready { source: under, kind, conversion: conversion(api, from, None, to, None)?, palette: Shown::Source(under) });
    }
    if asked.dither > 8 || asked.kind > 12 {
        return Err(Refusal::InvalidArgument.into());
    }
    let read = source_palette(ctx, api, under, from)?;
    let (write, palette) = if let Format::Index(depth) = to {
        let (colors, shown) = chosen(ctx, api, asked, 1_usize.wrapping_shl(u32::from(depth.bits())))?;
        (Some(colors), shown)
    } else if asked.palette != 0 {
        palette_at(ctx, api, asked.palette)?;
        (None, Shown::Given(asked.palette))
    } else {
        (None, Shown::None)
    };
    dithered(api, from, to, asked)?;
    if matches!(to, Format::Index(_)) && asked.threshold > 0.0 {
        return Err(unsupported(api, WindowscodecsCase::AlphaThreshold).into());
    }
    Ok(Ready { source: under, kind, conversion: conversion(api, from, read.as_ref(), to, write.as_ref())?, palette })
}

/// 画素の変換を作る。
///
/// # 契約
/// - 拒む: CMYK と他の形式の間は `CmykConversion` で止まる。要るパレットは [`prepared`] が先に確かめるので、無ければ E_INVALIDARG か WINCODEC_ERR_PALETTEUNAVAILABLE
/// - 後: 変換 @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式とパレットはどれでも (拒む)
#[flux_rs::spec(fn(&str, Format, Option<&Palette>, Format, Option<&Palette>) -> Result<Box<Conversion>, Halt>)]
fn conversion(api: &'static str, from: Format, read: Option<&Palette>, to: Format, write: Option<&Palette>) -> Result<Box<Conversion>, Halt> {
    match Conversion::new(from, read, to, write) {
        Ok(conversion) => Ok(Box::new(conversion)),
        Err(refused) => Err(refusal(api, refused)),
    }
}

/// 変換を作れない訳を、止まる訳か失敗の答えにする。
///
/// # 契約
/// - 後: CMYK は `CmykConversion` で止まる `Halt`。源のパレットは WINCODEC_ERR_PALETTEUNAVAILABLE、先のパレットは E_INVALIDARG @kani(wic_scaler_refusals_stop) @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(&str, Refused) -> Halt)]
pub(super) fn refusal(api: &'static str, refused: Refused) -> Halt {
    match refused {
        Refused::Cmyk => unsupported(api, WindowscodecsCase::CmykConversion).into(),
        Refused::SourcePalette => Refusal::PaletteUnavailable.into(),
        Refused::TargetPalette => Refusal::InvalidArgument.into(),
    }
}

/// 索引の源を色にするパレット。索引でない源は `None`。
///
/// # 契約
/// - 拒む: 索引の源がパレットを持たないか、色が無ければ `PaletteUnavailable`
/// - 後: 今の源のパレットの写し @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源を遅れて写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Format) -> Result<Option<Palette>, Halt>)]
pub(super) fn source_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, from: Format) -> Result<Option<Palette>, Halt> {
    if !matches!(from, Format::Index(_)) {
        return Ok(None);
    }
    let palette = source::palette(ctx, api, under)?;
    if palette.colors().is_empty() { Err(Refusal::PaletteUnavailable.into()) } else { Ok(Some(palette)) }
}

/// 索引の形式へ変えるときの色 (`most` 色まで) と、CopyPalette の答え。
///
/// # 契約
/// - 拒む: パレットを渡さずに種類が 0 か、決まったパレットの色が `most` 色より多ければ `InvalidArgument`。種類が 1 なら `OptimalPalette` で止まる
/// - 後: 渡したパレットが先で、`most` 色より多ければ切り詰めた写しを使う @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, Asked, usize) -> Result<(Palette, Shown), Halt>)]
fn chosen(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, asked: Asked, most: usize) -> Result<(Palette, Shown), Halt> {
    if asked.palette != 0 {
        let palette = palette_at(ctx, api, asked.palette)?;
        return match palette.colors().get(..most) {
            Some(kept) if palette.colors().len() > most => {
                let cut = Palette::custom(kept.to_vec()).ok_or(Refusal::InvalidArgument)?;
                Ok((cut.clone(), Shown::Own(cut)))
            }
            Some(_) | None => Ok((palette, Shown::Given(asked.palette))),
        };
    }
    if asked.kind == 1 {
        return Err(unsupported(api, WindowscodecsCase::OptimalPalette).into());
    }
    let palette = Palette::predefined(predefined_of(asked.kind).ok_or(Refusal::InvalidArgument)?, false);
    if palette.colors().len() > most {
        return Err(Refusal::InvalidArgument.into());
    }
    Ok((palette.clone(), Shown::Own(palette)))
}

/// ディザの引数を確かめる。
///
/// # 契約
/// - 拒む: 並べるディザ (1〜7) は、白黒と、渡した色のパレットへの変換なら `InvalidArgument`。結果の変わりうる変換の、0 でないディザは `DitheredConversion` で止まる
/// - 後: 8 ビットまでの源から 1 成分 8 ビット以上の形式への変換は、どのディザでも同じ画素 @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (拒む)
#[flux_rs::spec(fn(&str, Format, Format, Asked) -> Result<(), Halt>)]
fn dithered(api: &'static str, from: Format, to: Format, asked: Asked) -> Result<(), Halt> {
    if asked.dither == 0 {
        return Ok(());
    }
    // 白黒と、渡した色のパレットは、並べるディザ (1〜7) を受けない。
    if asked.dither < 8 && (to == Format::BlackWhite || (matches!(to, Format::Index(_)) && asked.palette != 0)) {
        return Err(Refusal::InvalidArgument.into());
    }
    let deep = matches!(from, Format::Gray16 | Format::Rgb48 | Format::Rgba64);
    let coarse = matches!(to, Format::Index(_) | Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Bgr555 | Format::Bgr565);
    if deep || coarse { Err(unsupported(api, WindowscodecsCase::DitheredConversion).into()) } else { Ok(()) }
}

/// IWICFormatConverter::CanConvert。
///
/// # 契約
/// - 拒む: 変換器でない物なら `End`。形式を読めないか書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は、二つとも知っている形式なら 1、そうでなければ 0 を書いて S_OK (初期化の前でもよい) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va, Va, Va)) -> Result<Reply, End>)]
fn can_convert(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, from, to, out): (u32, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICFormatConverter::CanConvert";
    object(ctx, API, this)?;
    settled(given(out).and_then(|()| {
        let known = known_at(ctx, API, from)?.is_some() && known_at(ctx, API, to)?.is_some();
        looked_up(ctx, if known { Listed::Converters } else { Listed::Everything })?;
        write(ctx, out, &u32::from(known).to_le_bytes())
    }))
}
