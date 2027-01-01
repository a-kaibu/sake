//! ID2D1RenderTarget::CreateBitmap (Windows 実機 guest/d2dbitmap.golden)。

use sake_vector::form::{self, LARGEST, Requested};
use sake_vector::image::{Area, Image};
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength, Span};
use sake_winapi::guest::Va;
use sake_winapi::step::Operation;

use super::others::refuse;
use super::{Kept, Keeping, Made, Maker, Placed, ask, device, placed};
use crate::bitmaps::fill_rows;
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, refused, words};

/// ID2D1RenderTarget::CreateBitmap。
pub struct CreateBitmap;

impl Operation for CreateBitmap {
    type Args = (ComObject, Span, Span, Va, DataLength, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// ビットマップの画素を組んで、残すことを頼む。
    ///
    /// # 契約
    /// - 拒む: 描画先でないか、NULL の記述か出力先か、測っていない形式か、画素を持てない大きさ
    /// - 後: 作ったビットマップの選択肢は D2D1_BITMAP_OPTIONS_NONE @test(sake::guests d2dchild::the_default_host_matches_windows)。点の数がどちらも 0 なら描画先の点の数。点の数の誤り、形式の誤り ([`form::bitmap_format`])、元の画素があるのに一行のバイト数が 0 か大き過ぎる誤り (E_INVALIDARG) の順に調べ、誤りなら NULL を書く。他は元の画素があれば写したビットマップを頼む @test(sake_d2d1_core::made::tests::bitmaps_are_checked_and_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, width, height, from, pitch, properties, out): Self::Args) -> Made {
        let device = device(&maker, this)?;
        let default = maker.resources.target_dots(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        given(&[properties, out])?;
        let [code, alpha, across, down] = words::<4>(&mut maker.guest, properties)?;
        let pixels = [width.0, height.0];
        let Some(dots) = form::dots([across, down].map(Real::from_bits), default) else {
            return refuse(maker.guest, out, E_INVALIDARG);
        };
        let format = match form::bitmap_format(pixels, Requested { code, alpha }).map_err(|case| refused(D2d1Case::from(case)))? {
            Ok(format) => format,
            Err(failure) => return refuse(maker.guest, out, failure),
        };
        if (from.get() != 0 && pitch.0 == 0) || pixels.iter().any(|side| *side > LARGEST) {
            return refuse(maker.guest, out, E_INVALIDARG);
        }
        let mut image = Image::new(pixels, format).ok_or_else(|| refused(D2d1Case::HugeImage))?;
        if from.get() != 0 {
            fill_rows(&mut maker.guest, &mut image, Area::whole(pixels.into()), (from, pitch.0))?;
        }
        ask(device, Kept::Pixels { image, dots, options: Some(0) }, out)
    }

    /// 作ったビットマップの番地を書く。
    ///
    /// # 契約
    /// - 後: 出力先に番地があり、答えは S_OK @test(sake_d2d1_core::made::tests::bitmaps_are_checked_and_copied)
    fn resume(maker: Maker<'_>, next: Placed, address: u32) -> Made {
        placed(maker.guest, next, address)
    }
}
