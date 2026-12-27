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

mod choice;
mod copying;

pub(super) use choice::{chosen_dither, clears, converting, dithered, order_of, refusal, source_palette};
use choice::prepared;
pub(super) use copying::{converted};
use copying::can_convert;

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
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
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
/// - 失敗: 変えうる ctx — 源の参照を増やした後で止まる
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
