//! ID2D1RenderTarget::CreateSharedBitmap (guest/d2dshare.golden)。
//!
//! ID2D1Bitmap を分け合うと画素を共有する新しいビットマップになる。IDXGISurface を分け合うと面のビットマップになる。

use sake_vector::form::{BGRA, DPI, Format, PREMULTIPLIED, Requested};
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::step::Operation;

use super::*;
use crate::cases::{E_INVALIDARG, WRONG_FACTORY};
use crate::drawing::{given, words};
use super::making::{source_of, written};
use crate::surface::{Surface, judge};

/// IID_ID2D1Bitmap と IID_ID2D1Bitmap1。
const BITMAPS: [[u32; 4]; 2] = [[0xA229_6057, 0x4099_EA42, 0x9F53_3B98, 0x2654_50B6], [0xA898_A84C, 0x4588_3873, 0xBFEB_8BB0, 0x41F0_8D97]];
/// IID_IDXGISurface。
const SURFACE: [u32; 4] = [0xCAFC_B56C, 0x4889_6AC3, 0x239E_47BF, 0xEC60_D2BB];
/// D2D1_ALPHA_MODE_STRAIGHT。
const STRAIGHT: u32 = 2;

/// 分け合う元のビットマップの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Original {
    /// 画素の形式。
    pub format: Format,
    /// 装置の文脈で作ったときの D2D1_BITMAP_OPTIONS。
    pub options: Option<u32>,
}

/// 分け合うビットマップの記述の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// 一インチの点の数。指定が無ければ `None`。
    Dots(Option<[Real; 2]>),
    /// 断る HRESULT。
    Turned(Refused),
}

/// D2D1_BITMAP_PROPERTIES の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Described {
    /// 頼む形式と透けの扱い。
    pub format: Requested,
    /// 横の一インチの点の数のビット。
    pub across: u32,
    /// 縦の一インチの点の数のビット。
    pub down: u32,
}

/// 元の形式 `source` のビットマップを分け合う記述を読み解く。測っていなければ `None`。
///
/// # 契約
/// - 後: 形式の違いと片方だけの点の数は E_INVALIDARG、透けの掛けていない指定は形式の誤り @test(sake_d2d1_core::surfaces::tests::sharing_descriptions_are_judged) @test(sake::guests d2dshare::the_default_host_matches_windows)
#[must_use]
pub fn wished(source: Format, Described { format: Requested { code, alpha }, across, down }: Described) -> Option<Wish> {
    if code != 0 && code != source.code {
        return Some(Wish::Turned(Refused::Argument));
    }
    if alpha == STRAIGHT {
        return Some(Wish::Turned(Refused::PixelFormat));
    }
    if alpha != 0 && alpha != source.alpha {
        return None;
    }
    let dots = [across, down].map(Real::from_bits);
    match dots.map(Real::is_zero) {
        [true, true] => Some(Wish::Dots(None)),
        [false, false] => dots.iter().all(|dots| dots.is_finite() && Real::ZERO.below(*dots)).then_some(Wish::Dots(Some(dots))),
        [true, false] | [false, true] => Some(Wish::Turned(Refused::Argument)),
    }
}

/// NULL を書いて `code`。
fn failed(surfacing: &mut Surfacing<'_>, out: Va, code: u32) -> Stepped {
    put(&mut surfacing.guest, out, &[0])?;
    done(code)
}

/// 番地 `from` の記述。
fn described(surfacing: &mut Surfacing<'_>, from: Va) -> Result<Described, Halt> {
    let [code, alpha, across, down] = words::<4>(&mut surfacing.guest, from)?;
    Ok(Described { format: Requested { code, alpha }, across, down })
}

/// ビットマップ `data` を分け合う頼み。
fn bitmap(surfacing: &mut Surfacing<'_>, this: u32, (data, properties, out): (u32, Va, Va)) -> Stepped {
    let Some(maker) = surfacing.objects.maker(data) else { return failed(surfacing, out, WRONG_FACTORY) };
    let original = surfacing.objects.original(data).ok_or_else(|| refused(D2d1Case::UnmeasuredSharing))?;
    let own = surfacing.objects.maker(this).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let beside = maker == own || surfacing.objects.source(maker).flatten().is_some_and(|source| surfacing.objects.source(own).flatten() == Some(source));
    if !beside || original.options.is_some_and(|options| options != 0) {
        return Err(refused(D2d1Case::UnmeasuredSharing));
    }
    let wish = if properties.get() == 0 { Some(Wish::Dots(None)) } else { wished(original.format, described(surfacing, properties)?) };
    let dots = match wish.ok_or_else(|| refused(D2d1Case::UnmeasuredSharing))? {
        Wish::Turned(why) => return failed(surfacing, out, hresult(why)?),
        Wish::Dots(Some(dots)) => dots,
        // 指定の無い点の数は 96。描画先が 96 点でないときは測っていない。
        Wish::Dots(None) => {
            if !target(surfacing, this)?.dots.iter().all(|dots| dots.equals(DPI)) {
                return Err(refused(D2d1Case::UnmeasuredSharing));
            }
            [DPI; 2]
        }
    };
    Ok(Step::Ask(Wanting::Share { maker: this, data, dots }, Surfaced::Writing { out: out.get() }))
}

/// ID2D1RenderTarget::CreateSharedBitmap。
pub struct CreateSharedBitmap;

impl Operation for CreateSharedBitmap {
    type Args = (ComObject, Va, ComObject, Va, Va);
    type State<'a> = Surfacing<'a>;
    type Ask = Wanting;
    type Next = Surfaced;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の引数、測っていない分け合い
    /// - 後: 知らない IID は E_INVALIDARG、D2D の物でない元は D2DERR_WRONG_RESOURCE_DOMAIN で NULL を書く。ビットマップは画素を分け合う物を頼み、面は面の資源を調べる @test(sake_d2d1_core::surfaces::tests::sharing_descriptions_are_judged) @test(sake::guests d2dshare::the_default_host_matches_windows)
    fn start(mut surfacing: Surfacing<'_>, (this, riid, data, properties, out): Self::Args) -> Stepped {
        target(&mut surfacing, this.0)?;
        given(&[riid, Va::new(data.0), out])?;
        let iid = words::<4>(&mut surfacing.guest, riid)?;
        if BITMAPS.contains(&iid) {
            return bitmap(&mut surfacing, this.0, (data.0, properties, out));
        }
        if iid != SURFACE {
            return failed(&mut surfacing, out, E_INVALIDARG);
        }
        // 面の記述は BGRA の掛けた透けだけが作れる。NULL も形式の指定の無い記述と同じく断られる。
        let [code, alpha, across, down] = if properties.get() == 0 { [0; 4] } else { words::<4>(&mut surfacing.guest, properties)? };
        if [code, alpha] != [BGRA, PREMULTIPLIED] {
            return failed(&mut surfacing, out, hresult(Refused::PixelFormat)?);
        }
        if [across, down] != [0, 0] {
            return Err(refused(D2d1Case::UnmeasuredSharing));
        }
        let source = source_of(&mut surfacing, this.0)?;
        Ok(Step::Ask(Wanting::Find { surface: data.0, source }, Surfaced::Sharing { this: this.0, out: out.get() }))
    }

    /// # 契約
    /// - 後: 面のビットマップは面の参照を持ち、点の数は 96。作ったポインタを書く @test(sake::guests d2dshare::the_default_host_matches_windows)
    fn resume(mut surfacing: Surfacing<'_>, next: Surfaced, replied: Replied) -> Stepped {
        match (next, replied) {
            (Surfaced::Sharing { this, out }, Replied::Found(found)) => {
                let (format, options) = judge(Surface { format: found.format, bind: found.bind }, None).map_err(|_| refused(D2d1Case::UnmeasuredSharing))?;
                if format.code != BGRA {
                    return Err(refused(D2d1Case::UnmeasuredSharing));
                }
                let held = Shared { surface: found.id, pixels: found.pixels, format, dots: [DPI; 2], options };
                Ok(Step::Ask(Wanting::Make { maker: this, held, retain: true }, Surfaced::Writing { out }))
            }
            (Surfaced::Writing { out }, Replied::Word(address)) => written(&mut surfacing, out, address),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}
