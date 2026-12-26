//! 画素の形式の変換器 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 初期化は一度だけ。引数の形を断ったときだけやり直せて、その後で断ると、源の参照を二つ持ったまま使えない物になる。
//! - 変換の表 (一番近い色) は初期化のときに決まり、源の画素・大きさ・解像度は後から読む。
//! - 源と同じ形式への変換は、ディザもしきい値もパレットも見ずに源をそのまま渡す。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_image::{Converting, Dither, Errors, Format, Order, Palette, Rect, Refused, Size, clear_below};

use std::rc::Rc;

use super::{Listed, Windowscodecs};
use super::cases::WindowscodecsCase;
use super::factory::{format_at, known_at, looked_up};
use super::foreign;
use super::loads::{self, inked};
use super::objects::{Halt, Object, add_ref, given, object, object_mut, palette_at, query_interface, release, retain, settled, write};
use super::palette::{predefined_of, sampled};
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::lines;
use sake_windowscodecs_core::words::{Halves, entries};
use super::source::{self, Rows, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, EnumNumber, Offset, ValueType};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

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
#[derive(Debug, Save)]
pub(crate) enum Converter {
    /// 初期化の前。
    #[save(1)]
    New,
    /// 初期化していない源を断った後 (その源の参照を一つ持つ)。もう一度初期化でき、そのとき古い参照は減らさない。
    #[save(2)]
    Refused(#[save(1)] u32),
    /// 源を決めた後で初期化を断った (源の参照を二つ持つ)。
    #[save(3)]
    Broken(#[save(1)] u32),
    /// 初期化した。
    #[save(4)]
    Ready(#[save(1)] Ready),
    /// ゲストの作った源の、大きさか形式を聞くところで断った後 (源の参照を一つ持つ)。[`Converter::Refused`] と同じように扱う。
    #[save(5)]
    RefusedOutside(#[save(1)] u32),
    /// ゲストの作った源を決めた後で断った (源の参照を二つ持つ)。
    #[save(6)]
    BrokenOutside(#[save(1)] u32),
    /// ゲストの作った CMYK の源を bgra32 にする準備の後で断った (源の参照を三つ持つ)。
    #[save(7)]
    BrokenInked(#[save(1)] u32),
}

/// CopyPalette の答え。
#[derive(Clone, Debug, Save)]
pub(super) enum Shown {
    /// 持たない。
    #[save(1)]
    None,
    /// 源のパレット。
    #[save(2)]
    Source(#[save(1)] u32),
    /// 渡されたパレットの物 (参照を一つ持ち、後の書き換えも見える)。
    #[save(3)]
    Given(#[save(1)] u32),
    /// 自分のパレット。
    #[save(4)]
    Own(#[save(1)] Palette),
}

/// 初期化した変換器がゲストの作った源に持つ参照の数。
pub(super) const OUTSIDE_HOLDS: usize = 3;

/// 初期化した変換器。
#[derive(Debug, Save)]
pub(crate) struct Ready {
    /// 源。
    #[save(1)]
    pub(super) source: u32,
    /// 源の種類。
    #[save(2)]
    pub(super) kind: Kind,
    /// 変換。
    #[save(3)]
    pub(super) conversion: Rc<Converting>,
    /// 前の写しから引き継ぐディザの誤差。
    #[save(4)]
    pub(super) errors: Errors,
    /// CopyPalette の答え。
    #[save(5)]
    pub(super) palette: Shown,
    /// ゲストの作った源なら、初期化のときにその答えた大きさ。
    #[save(6, absent = None)]
    pub(super) outside: Option<Size>,
}

impl Converter {
    /// 初期化した中身。
    ///
    /// # 契約
    /// - 拒む: 初期化していないか、初期化を断った後なら `WrongState`
    /// - 後: 初期化した中身を貸す @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    pub(super) const fn ready(&self) -> Result<&Ready, Refusal> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::Broken(_) | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Err(Refusal::WrongState),
            Converter::Ready(ready) => Ok(ready),
        }
    }

    /// まだ初期化できること: 初期化の前か、源を断っただけ。
    ///
    /// # 契約
    /// - 拒む: 初期化した後と、使えなくなった後は WINCODEC_ERR_WRONGSTATE
    /// - 後: 何も変えない @test(sake::guests wicguestconv::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    pub(super) const fn open(&self) -> Result<(), Refusal> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::RefusedOutside(_) => Ok(()),
            Converter::Broken(_) | Converter::Ready(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Err(Refusal::WrongState),
        }
    }

    /// ゲストの作った源を持っていれば、その番地と持つ参照の数。
    ///
    /// # 契約
    /// - 後: 断った後は一つから三つ、初期化した後は三つ @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake::guests wicguestcut::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) const fn outside(&self) -> Option<(u32, usize)> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::Broken(_) => None,
            Converter::RefusedOutside(source) => Some((*source, 1)),
            Converter::BrokenOutside(source) => Some((*source, 2)),
            Converter::BrokenInked(source) => Some((*source, 3)),
            Converter::Ready(ready) => match ready.outside {
                Some(_) => Some((ready.source, OUTSIDE_HOLDS)),
                None => None,
            },
        }
    }

    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源への参照を、初期化していない源を断った後は一つ、使えなくなった後は二つ、他は [`Kind::converter_holds`] の数と、渡されたパレットへの参照 @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            // ゲストの作った源の参照は、消すときにゲストの Release を呼ぶ ([`Converter::outside`])。
            Converter::New | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Vec::new(),
            Converter::Refused(source) => vec![*source],
            Converter::Broken(source) => vec![*source; 2],
            Converter::Ready(ready) => {
                let converts = ready.conversion.from() != ready.conversion.to();
                let mut held = if ready.outside.is_some() { Vec::new() } else { vec![ready.source; ready.kind.converter_holds(converts)] };
                if let Shown::Given(palette) = ready.palette {
                    held.push(palette);
                }
                held
            }
        }
    }
}

/// Initialize の、形式の他の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asked {
    /// WICBitmapDitherType。
    #[save(1)]
    pub(super) dither: u32,
    /// パレットの物 (NULL なら 0)。
    #[save(2)]
    pub(super) palette: u32,
    /// 透明度のしきい値。
    #[save(3)]
    pub(super) threshold: f64,
    /// WICBitmapPaletteType。
    #[save(4)]
    pub(super) kind: u32,
}

/// WICConvertBitmapSource の引数: ディザもしきい値も無く、索引の形式へは絵の色から選んだパレットを使う。
pub(super) const CHOSEN: Asked = Asked { dither: 0, palette: 0, threshold: 0.0, kind: 1 };

/// IWICFormatConverter::Initialize。
///
/// # 契約
/// - 拒む: 変換器でない物、WIC の物でない源とパレットなら `End`
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL と 0〜100 でないしきい値は E_INVALIDARG で、変換器は前のまま。初期化していない源はその源の答えで、その源の参照を一つ持つが、もう一度初期化できる (前に断った源の参照は減らさない)。その後の拒み (知らない形式・範囲の外のディザかパレットの種類・要るパレットが無い) は変換器を使えなくする。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Va, EnumNumber, EnumNumber, Offset, Offset, ValueType)) -> Result<Reply, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, format, dither, palette, low, high, kind): (ComObject, ComObject, Va, EnumNumber, EnumNumber, Offset, Offset, ValueType)) -> Result<Reply, End> {
    let threshold = Halves { low: low.0, high: high.0 }.double();
    let asked = Asked { dither: dither.0, palette: palette.0, threshold, kind: kind.0 };
    if super::transform::guest_source(ctx, under.0) {
        return match foreign::convert::start(ctx, this.0, under.0, format, asked) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(initialized(ctx, "IWICFormatConverter::Initialize", this.0, under.0, format, asked))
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
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, Va, Asked) -> Result<(), Halt>)]
pub(super) fn initialized(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, under: u32, format: Va, asked: Asked) -> Result<(), Halt> {
    let Object::Converter(state) = object(ctx, api, this)? else { return Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) };
    state.open()?;
    given(Va::new(under))?;
    let clear = clear_below(asked.threshold).ok_or(Refusal::InvalidArgument)?;
    if let Err(refused) = source::outside(ctx, api, under) {
        if matches!(refused, Halt::Answer(_)) {
            retain(ctx, api, under)?;
            *object_mut(ctx, api, this)? = Object::Converter(Converter::Refused(under));
        }
        return Err(refused);
    }
    let next = match prepared(ctx, api, under, format, (asked, clear)) {
        Ok(ready) => Converter::Ready(ready),
        Err(Halt::End(end)) => return Err(end.into()),
        Err(refused @ Halt::Answer(_)) => {
            let broken = Converter::Broken(under);
            for held in broken.holds() {
                retain(ctx, api, held)?;
            }
            *object_mut(ctx, api, this)? = Object::Converter(broken);
            return Err(refused);
        }
    };
    for held in next.holds() {
        retain(ctx, api, held)?;
    }
    *object_mut(ctx, api, this)? = Object::Converter(next);
    Ok(())
}

/// 源から形式 `format` への変換を用意する。`clear` は、頼まれたしきい値から求めた透明にする値。
///
/// # 契約
/// - 拒む: 知らない形式は `ComponentNotFound`、範囲の外のディザかパレットの種類は `InvalidArgument`、パレットの無い索引の源は `PaletteUnavailable`、索引の形式へのパレットの拒みは [`chosen`]
/// - 後: 変換と CopyPalette の答え。CMYK と他の間なら最後のエラーは [`inked`] @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, (Asked, u8)) -> Result<Ready, Halt>)]
fn prepared(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, format: Va, (asked, clear): (Asked, u8)) -> Result<Ready, Halt> {
    let to = format_at(ctx, api, format)?;
    let from = source::facts(ctx, api, under)?.format;
    let kind = object(ctx, api, under)?.kind();
    let order = Order { from, source: None, to, target: None, dither: Dither::None, clear: 0 };
    if from == to {
        return Ok(Ready { source: under, kind, conversion: Rc::new(Converting::new(order).map_err(refusal)?), errors: Errors::default(), palette: Shown::Source(under), outside: None });
    }
    let dither = dithered(ctx, from, to, asked)?;
    let read = source_palette(ctx, api, under, from)?;
    let (conversion, palette) = converting(ctx, api, under, order_of(order, dither, clear), asked, (read.as_ref(), None))?;
    Ok(Ready { source: under, kind, conversion, errors: Errors::default(), palette, outside: None })
}

/// ディザを決め、CMYK と他の間なら最後のエラーを [`inked`] にする。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument`
/// - 後: 変換に使うディザ @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くところで止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, Format, Asked) -> Result<Dither, Halt>)]
pub(super) fn dithered(ctx: &mut Ctx<'_, '_, Windowscodecs>, from: Format, to: Format, asked: Asked) -> Result<Dither, Halt> {
    // CMYK の源は bgra32 にしてから、頼まれた形式へ変える。bgra32 が先なら、後の変換が無いのでディザとパレットの種類を見ない。
    if from == Format::Cmyk32 {
        inked(ctx)?;
    }
    let dither = chosen_dither(from, to, asked)?;
    if to == Format::Cmyk32 {
        inked(ctx)?;
    }
    Ok(dither)
}

/// 頼まれたディザ。CMYK の源を bgra32 にするだけなら、ディザとパレットの種類を見ない。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument`
/// - 後: 変換に使うディザ @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (拒む)
pub(super) const fn chosen_dither(from: Format, to: Format, asked: Asked) -> Result<Dither, Refusal> {
    let unseen = matches!((from, to), (Format::Cmyk32, Format::Bgra32));
    match (asked.kind <= 12, Dither::of(asked.dither)) {
        (true, Some(dither)) => Ok(dither),
        _ if unseen => Ok(Dither::None),
        _ => Err(Refusal::InvalidArgument),
    }
}

/// [`Order`] のディザとしきい値を決める。
///
/// # 契約
/// - 後: ディザと透明にする値の他は `order` のまま @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (写すだけ)
pub(super) const fn order_of(order: Order<'_>, dither: Dither, clear: u8) -> Order<'_> {
    Order { dither, clear, ..order }
}

/// 源のパレット `read` を使う変換と、CopyPalette の答え。
///
/// # 契約
/// - 拒む: 索引の形式へのパレットの拒みは [`chosen`]。渡したパレットがパレットでなければ `End`
/// - 後: 変換と CopyPalette の答え @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵の色を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Order, Asked, (Option<&Palette>, Option<Palette>)) -> Result<(Rc<Converting>, Shown), Halt>)]
pub(super) fn converting(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, order: Order<'_>, asked: Asked, (read, picked): (Option<&Palette>, Option<Palette>)) -> Result<(Rc<Converting>, Shown), Halt> {
    let (write, palette) = if let Format::Index(depth) = order.to {
        let (colors, shown) = chosen(ctx, api, under, asked, (entries(depth), picked))?;
        (Some(colors), shown)
    } else if asked.palette != 0 {
        palette_at(ctx, api, asked.palette)?;
        (None, Shown::Given(asked.palette))
    } else {
        (None, Shown::None)
    };
    let order = Order { source: read, target: write.as_ref(), ..order };
    Ok((Rc::new(Converting::new(order).map_err(refusal)?), palette))
}

/// 変換を作れない訳の、失敗の答え。
///
/// # 契約
/// - 後: 源のパレットは WINCODEC_ERR_PALETTEUNAVAILABLE、先のパレットと並べるディザは E_INVALIDARG @kani(wic_scaler_refusals_stop) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicdither::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
pub(super) const fn refusal(refused: Refused) -> Refusal {
    match refused {
        Refused::SourcePalette => Refusal::PaletteUnavailable,
        Refused::TargetPalette | Refused::Pattern => Refusal::InvalidArgument,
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

/// 中央値分割のパレットに、しきい値があれば透明な黒を足す源の形式か (アルファを持つか、索引か、bgra32 にしてから読む CMYK)。
///
/// # 契約
/// - 後: 足すなら真 @test(sake::guests wicguestcutclear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式はどれでも
pub(super) const fn clears(format: Format) -> bool {
    match format {
        Format::Bgra32 | Format::Pbgra32 | Format::Rgba32 | Format::Prgba32 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) | Format::Cmyk32 => true,
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Rgb32 | Format::Rgb48 => false,
    }
}

/// 索引の形式へ変えるときの色 (`most` 色まで) と、CopyPalette の答え。
///
/// # 契約
/// - 拒む: パレットを渡さずに種類が 0 か、決まったパレットの色が `most` 色より多ければ `InvalidArgument`。種類が 1 なら [`sampled`] の拒み
/// - 後: 渡したパレットが先で、`most` 色より多ければ切り詰めた写しを使う。種類が 1 なら絵の色から選び、しきい値が 0 でなければ透明な色を含める @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicdither::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵の色を読む途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Asked, (usize, Option<Palette>)) -> Result<(Palette, Shown), Halt>)]
fn chosen(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, asked: Asked, (most, picked): (usize, Option<Palette>)) -> Result<(Palette, Shown), Halt> {
    if asked.palette != 0 {
        let palette = palette_at(ctx, api, asked.palette)?;
        // 渡したパレットは、決まったパレットの色でも、渡した色として扱う (並べるディザを受けない)。
        let kept = palette.colors().get(..most).absent(Absent::PastEnd, palette.colors()).to_vec();
        let cut = Palette::custom(kept).ok_or(Refusal::InvalidArgument)?;
        let shown = if palette.colors().len() > most { Shown::Own(cut.clone()) } else { Shown::Given(asked.palette) };
        return Ok((cut, shown));
    }
    if asked.kind == 1 {
        // ゲストの作った源の色は、聞き終えた後で `picked` に来る。
        let palette = if let Some(palette) = picked {
            palette
        } else {
            let transparent = asked.threshold > 0.0 && clears(source::facts(ctx, api, under)?.format);
            sampled(ctx, api, under, most, transparent)?
        };
        return Ok((palette.clone(), Shown::Own(palette)));
    }
    let palette = Palette::predefined(predefined_of(asked.kind).ok_or(Refusal::InvalidArgument)?, false);
    if palette.colors().len() > most {
        return Err(Refusal::InvalidArgument.into());
    }
    Ok((palette.clone(), Shown::Own(palette)))
}

/// 変換器 `this` の矩形の画素を、源から読んで変える。
///
/// # 契約
/// - 拒む: 源の拒み
/// - 後: 変えた画素。値をそのまま写す変換なら、行の端のビットも源のまま。誤差を散らす変換は源を一行ずつ読み、続きでない行からなら、始めの行から矩形の幅でたどり直す @test(sake::guests wicspread::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicgrays::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源を読む途中で止まる。それまでの行の誤差は残る
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(super) fn converted(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    let taken = ready(ctx, api, this)?;
    let (source, conversion) = (taken.source, Rc::clone(&taken.conversion));
    if conversion.copies() {
        return source::rows(ctx, api, source, rect);
    }
    let Rect { x, y, size: Size { width, height } } = rect;
    let (read, write) = (source::row_len(conversion.from(), width)?, source::row_len(conversion.to(), width)?);
    let mut bytes = Vec::new();
    if !conversion.carries() {
        let under = source::rows(ctx, api, source, rect)?;
        let mut errors = Errors::default();
        for (row, down) in under.bytes.chunks(read.max(1)).zip(y..) {
            let start = bytes.len();
            bytes.extend(std::iter::repeat_n(0, write));
            if let Some(target) = bytes.get_mut(start..) {
                conversion.row(&mut errors, sake_image::Run { x, y: down, width }, row, target);
            }
        }
        return Ok(Rows { bytes, whole: false });
    }
    let lead = conversion.lead(&ready(ctx, api, this)?.errors, y).absent(Absent::NotFound, y);
    for down in lead..lines(Rect { x, y, size: Size { width, height } }).end {
        let left = if down < y { 0 } else { x };
        let under = source::rows(ctx, api, source, Rect { x: left, y: down, size: Size { width, height: 1 } })?;
        let start = bytes.len();
        if down >= y {
            bytes.extend(std::iter::repeat_n(0, write));
        }
        let target = bytes.get_mut(start..).absent_default(Absent::PastEnd);
        conversion.row(&mut ready(ctx, api, this)?.errors, sake_image::Run { x: left, y: down, width }, &under.bytes, target);
    }
    Ok(Rows { bytes, whole: false })
}

/// 初期化した変換器 `this` を書き換えるために借りる。
///
/// # 契約
/// - 拒む: 初期化した変換器でなければ `End`
/// - 後: 中身を貸す @test(sake::guests wicspread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き換えるために借りる。中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Ready, Halt>)]
fn ready<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'a mut Ready, Halt> {
    let Object::Converter(Converter::Ready(ready)) = object_mut(ctx, api, this)? else { return Err(state("画素の形式の変換器").into()) };
    Ok(ready)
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
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
fn can_convert(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, from, to, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICFormatConverter::CanConvert";
    object(ctx, API, this.0)?;
    settled(given(out).and_then(|()| {
        let (from, to) = (known_at(ctx, API, from)?, known_at(ctx, API, to)?);
        let known = from.is_some() && to.is_some();
        looked_up(ctx, if known { Listed::Converters } else { Listed::Everything })?;
        if known && from != to && (from == Some(Format::Cmyk32) || to == Some(Format::Cmyk32)) {
            loads::ink_asked(ctx)?;
        }
        write(ctx, out, &u32::from(known).to_le_bytes())
    }))
}
