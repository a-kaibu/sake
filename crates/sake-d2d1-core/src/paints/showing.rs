//! 装置の文脈の、ビットマップかブラシを使って描く呼び出し。DXGI の面のビットマップは、描く前に面の画素をホストに読ませる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber, Hbitmap};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Painter, draw_bitmap, draw_ellipse, draw_geometry, draw_image, draw_interpolated_bitmap, draw_line, draw_rectangle, draw_rounded_rectangle, fill_context_opacity_mask, fill_ellipse, fill_geometry, fill_opacity_mask, fill_rectangle, fill_rounded_rectangle};
use crate::drawing::refused;
use crate::surfaces::{Replied, Wanting};

/// 引数一つと、保存する語。
trait Word: Copy {
    fn word(self) -> u32;
    fn from_word(word: u32) -> Self;
}

impl Word for ComObject {
    fn word(self) -> u32 {
        self.0
    }

    fn from_word(word: u32) -> Self {
        ComObject(word)
    }
}

impl Word for Va {
    fn word(self) -> u32 {
        self.get()
    }

    fn from_word(word: u32) -> Self {
        Va::new(word)
    }
}

impl Word for Real {
    fn word(self) -> u32 {
        self.bits()
    }

    fn from_word(word: u32) -> Self {
        Real::from_bits(word)
    }
}

impl Word for EnumNumber {
    fn word(self) -> u32 {
        self.0
    }

    fn from_word(word: u32) -> Self {
        EnumNumber(word)
    }
}

impl Word for Hbitmap {
    fn word(self) -> u32 {
        self.0
    }

    fn from_word(word: u32) -> Self {
        Hbitmap(word)
    }
}

/// 引数の語の数の限り。
const WORDS: usize = 8;

/// 面の画素を読んだ後に描く呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Showing {
    /// 描く方法。
    method: Method,
    /// 引数の語。
    words: [u32; WORDS],
}

/// 方法ごとの、`Operation` の型と、読んだ後の呼び出しを作る。`source` は面を読むかを調べる引数。
macro_rules! shown_methods {
    ($($(#[$doc:meta])+ $kind:ident => $draw:ident($this:ident: $first:ty, $($arg:ident: $type:ty),+) from $source:ident;)+) => {
        /// 描く方法。
        #[derive(Clone, Copy, Debug, Save)]
        enum Method {
            $($(#[$doc])+ $kind,)+
        }

        $(
            $(#[$doc])+
            pub struct $kind;

            impl Operation for $kind {
                type Args = ($first, $($type),+);
                type State<'a> = Painter<'a>;
                type Ask = Wanting;
                type Next = Showing;

                /// # 契約
                /// - 拒む: 描く方法の拒むものと、描けると測っていない面のビットマップ
                /// - 後: 面のビットマップは画素を読ませてから、他はすぐに描く @test(sake::guests d2doff::the_default_host_matches_windows) @test(sake::guests d2doffimage::the_default_host_matches_windows) @test(sake::guests d2doffbrush::the_default_host_matches_windows)
                fn start(painter: Painter<'_>, ($this, $($arg),+): Self::Args) -> Result<Step<Wanting, Showing>, Halt> {
                    let (drawn, used) = ($this.word(), $source.word());
                    let mut words = [0; WORDS];
                    for (slot, word) in words.iter_mut().zip([$this.word(), $($arg.word()),+]) {
                        *slot = word;
                    }
                    let showing = Showing { method: Method::$kind, words };
                    if painter.painting.surfaced(drawn, used).map_err(refused)? {
                        Ok(Step::Ask(Wanting::Snapshot(used), showing))
                    } else {
                        shown(painter, showing)
                    }
                }

                /// # 契約
                /// - 後: 読んだ画素で描く @test(sake::guests d2doff::the_default_host_matches_windows)
                fn resume(painter: Painter<'_>, next: Showing, _: Replied) -> Result<Step<Wanting, Showing>, Halt> {
                    shown(painter, next)
                }
            }
        )+

        /// 面の画素を読んだ後の呼び出し `showing` を描いて、画素を捨てる。
        fn shown(painter: Painter<'_>, showing: Showing) -> Result<Step<Wanting, Showing>, Halt> {
            let Painter { painting, mut guest } = painter;
            let mut words = showing.words.into_iter();
            let mut next = || words.next().absent(Absent::PastEnd, 0);
            let drawn = match showing.method {
                $(Method::$kind => {
                    let args = (<$first>::from_word(next()), $(<$type>::from_word(next())),+);
                    $draw(Painter { painting: &mut *painting, guest: guest.reborrow() }, args)
                })+
            };
            painting.forget();
            drawn.map(Step::Done)
        }
    };
}

shown_methods! {
    /// ID2D1RenderTarget::DrawBitmap (装置の文脈)。
    DrawBitmap => draw_bitmap(this: ComObject, bitmap: ComObject, place: Va, opacity: Real, sampling: EnumNumber, source: Va) from bitmap;
    /// ID2D1DeviceContext::DrawBitmap。
    DrawInterpolatedBitmap => draw_interpolated_bitmap(this: ComObject, bitmap: ComObject, place: Va, opacity: Real, mode: EnumNumber, source: Va, view: Va) from bitmap;
    /// ID2D1DeviceContext::DrawImage。
    DrawImage => draw_image(this: ComObject, image: ComObject, offset: Va, rectangle: Va, mode: EnumNumber, composite: EnumNumber) from image;
    /// ID2D1RenderTarget::DrawLine (装置の文脈)。
    DrawLine => draw_line(this: ComObject, x0: Real, y0: Real, x1: Real, y1: Real, brush: ComObject, width: Real, style: ComObject) from brush;
    /// ID2D1RenderTarget::DrawRectangle (装置の文脈)。
    DrawRectangle => draw_rectangle(this: ComObject, rect: Va, brush: ComObject, width: Real, style: ComObject) from brush;
    /// ID2D1RenderTarget::FillRectangle (装置の文脈)。
    FillRectangle => fill_rectangle(this: ComObject, rect: Va, brush: ComObject) from brush;
    /// ID2D1RenderTarget::DrawRoundedRectangle (装置の文脈)。
    DrawRoundedRectangle => draw_rounded_rectangle(this: ComObject, rect: Va, brush: ComObject, width: Real, style: ComObject) from brush;
    /// ID2D1RenderTarget::FillRoundedRectangle (装置の文脈)。
    FillRoundedRectangle => fill_rounded_rectangle(this: ComObject, rect: Va, brush: ComObject) from brush;
    /// ID2D1RenderTarget::DrawEllipse (装置の文脈)。
    DrawEllipse => draw_ellipse(this: ComObject, ellipse: Va, brush: ComObject, width: Real, style: ComObject) from brush;
    /// ID2D1RenderTarget::FillEllipse (装置の文脈)。
    FillEllipse => fill_ellipse(this: ComObject, ellipse: Va, brush: ComObject) from brush;
    /// ID2D1RenderTarget::DrawGeometry (装置の文脈)。
    DrawGeometry => draw_geometry(this: ComObject, geometry: ComObject, brush: ComObject, width: Real, style: ComObject) from brush;
    /// ID2D1RenderTarget::FillGeometry (装置の文脈)。
    FillGeometry => fill_geometry(this: ComObject, geometry: ComObject, brush: ComObject, mask: Hbitmap) from brush;
    /// ID2D1RenderTarget::FillOpacityMask (装置の文脈)。
    FillOpacityMask => fill_opacity_mask(this: ComObject, mask: ComObject, brush: ComObject, content: EnumNumber, place: Va, source: Va) from mask;
    /// ID2D1DeviceContext::FillOpacityMask。
    FillContextOpacityMask => fill_context_opacity_mask(this: ComObject, mask: ComObject, brush: ComObject, place: Va, source: Va) from mask;
}
