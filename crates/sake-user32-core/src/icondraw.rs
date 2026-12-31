//! アイコンの絵を DC に描く DrawIconEx・DrawIcon。
//!
//! Windows 実機 (guest/seldir.golden、808) で測った規則:
//! - DI_NORMAL は、AND の面が 1 の画素に元の色を残し、0 の画素を黒にしてから、XOR の面が 1 の画素を反転する。DI_MASK は AND の面を、
//!   DI_IMAGE は XOR の面を、1 を白・0 を黒にして写す。どれも面の外は切り、答えは TRUE で最後のエラーは変えない。
//! - 幅と高さの 0 はアイコンの大きさ。
//! - NULL の DC は ERROR_INVALID_HANDLE、NULL と壊したアイコンは ERROR_INVALID_CURSOR_HANDLE で、どちらも 0。DC を先に見る。
//!
//! フォルダーのアイコンの絵は Windows の版ごとに違うので、sake の絵 ([`folder_pixel`]) を持つ。

use core::marker::PhantomData;

use sake_core::end::{Broken, Case};
use sake_gdi32_core::surface::Rgb;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Coord, Extent, Flags, Hbrush, Hdc, Hicon, Index};
use sake_winapi::error::WinError;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::captionicons::CaptionIcons;
use crate::cases::User32Case;
use crate::cursors::calls::SharedHandles;
use crate::cursors::icons::{Standing, standing};
use crate::cursors::{Cursors, Hcursor, Picture};
use crate::icon::mono_bit;
use crate::stretched::{Cells, DRAWN, Side, folded, source};

#[cfg(test)]
mod tests;

/// 黒。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// 白。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };

/// 描く面 (DrawIconEx の旗 DI_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// DI_NORMAL。
    Normal,
    /// DI_MASK。
    Mask,
    /// DI_IMAGE。
    Image,
}

/// 旗 `flags` の描く面。
///
/// # 契約
/// - 拒む: 1・2・3 の他の旗 (Windows で測っていない) は `None` @test(only_three_flags_are_measured)
/// - 後: 1 は AND の面、2 は XOR の面、3 は両方 @test(only_three_flags_are_measured)
#[must_use]
pub const fn part_of(flags: u32) -> Option<Part> {
    match flags {
        1 => Some(Part::Mask),
        2 => Some(Part::Image),
        3 => Some(Part::Normal),
        _ => None,
    }
}

/// 一つの画素の AND と XOR の面のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits {
    /// AND の面。
    pub and: bool,
    /// XOR の面。
    pub xor: bool,
}

/// 白黒のアイコンの面の画素 `bits` を、元の色 `old` の上に描いた色。
///
/// # 契約
/// - 後: 面の一つだけなら、その 1 が白、0 が黒。両方なら、AND が 1 の画素は元の色、0 の画素は黒で、XOR が 1 なら反転 @test(the_planes_mix_with_the_old_color)
#[must_use]
pub const fn mono_pixel(part: Part, bits: Bits, old: Rgb) -> Rgb {
    match (part, bits.and, bits.xor) {
        (Part::Mask, true, _) | (Part::Image, _, true) | (Part::Normal, false, true) => WHITE,
        (Part::Mask, false, _) | (Part::Image, _, false) | (Part::Normal, false, false) => BLACK,
        (Part::Normal, true, false) => old,
        (Part::Normal, true, true) => Rgb { red: !old.red, green: !old.green, blue: !old.blue },
    }
}

/// フォルダーの絵の (`at.x`, `at.y`) の色。絵の無い所は `None`。
///
/// # 契約
/// - 拒む: フォルダーの形の外は `None` @test(the_folder_leaves_a_margin)
/// - 後: 形の縁は濃い黄、見出しの札と奥の板は中の黄、手前の板は明るい黄 @test(the_folder_leaves_a_margin)
#[must_use]
pub const fn folder_pixel(at: Point<u32>) -> Option<Rgb> {
    const EDGE: Rgb = Rgb { red: 0xB8, green: 0x86, blue: 0x2B };
    const BACK: Rgb = Rgb { red: 0xE8, green: 0xB9, blue: 0x4A };
    const FRONT: Rgb = Rgb { red: 0xFF, green: 0xDC, blue: 0x7C };
    let (x, y) = (at.x, at.y);
    let tab = x >= 2 && x <= 13 && y >= 5 && y <= 8;
    let body = x >= 2 && x <= 29 && y >= 8 && y <= 27;
    if !tab && !body {
        return None;
    }
    if x == 2 || x == 29 || y == 5 || y == 27 || (tab && x == 13 && y < 8) || (y == 8 && x >= 13) {
        return Some(EDGE);
    }
    Some(if y < 12 { BACK } else { FRONT })
}

/// 描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// DrawIconEx: 絵の大きさのまま、面 `part` を写す。
    Exact {
        /// 描く面。
        part: Part,
    },
    /// DrawIcon: `width` x `height` の絵を 32x32 に引き伸ばして DI_NORMAL と同じに描く。
    Stretched {
        /// 絵の幅。
        width: u32,
        /// 絵の高さ。
        height: u32,
    },
}

/// 絵 `picture` の (`at.x`, `at.y`) を元の色 `old` の上に描いた色。
fn drawn(picture: &Picture, part: Part, at: Point<u32>, old: Rgb) -> Option<Rgb> {
    match picture {
        Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono)) => {
            let [and, xor] = &mono.planes;
            let bit = |plane: &[u8]| mono_bit(plane, mono.size.0, at);
            Some(mono_pixel(part, Bits { and: bit(and)?, xor: bit(xor)? }, old))
        }
        Picture::Folder => Some(folder_pixel(at).absent(Absent::Declined, old)),
        Picture::Resource(_, _, None) | Picture::Extracted(None) | Picture::Indirect(_) | Picture::Stock(_) => None,
    }
}

/// DrawIcon の、元の区間 `cells` の画素を畳んで描いた色。白黒の面は面ごとに論理積をとる。
fn stretched(picture: &Picture, cells: Cells, old: Rgb) -> Option<Rgb> {
    let (Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono))) = picture else {
        return drawn(picture, Part::Normal, Point { x: cells.columns.start, y: cells.lines.start }, old);
    };
    let [and, xor] = &mono.planes;
    let plane = |plane: &[u8]| folded(cells.clone(), |x, y| mono_bit(plane, mono.size.0, Point { x, y }));
    Some(mono_pixel(Part::Normal, Bits { and: plane(and)?, xor: plane(xor)? }, old))
}

/// 描く頼み。DC `dc` の (`x`, `y`) から大きさ `size` に、絵を描く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paint {
    /// DC。
    pub dc: u32,
    /// 左。
    pub x: i32,
    /// 上。
    pub y: i32,
    /// 描く大きさ。
    pub size: Size<u32>,
    /// 絵。
    pub picture: Picture,
    /// 描き方。
    pub method: Method,
}

impl Paint {
    /// 描く範囲の (`at.x`, `at.y`) の、元の色 `old` の上に描いた色。絵の無い画素は `None`。
    ///
    /// # 契約
    /// - 拒む: 絵の無い画素は `None` @test(the_paint_draws_the_planes)
    /// - 後: [`Method::Exact`] は面の画素、[`Method::Stretched`] は元の区間を畳んだ画素 @test(the_paint_draws_the_planes) @test(sake::guests drawsize::the_default_host_matches_windows)
    #[must_use]
    pub fn pixel(&self, at: Point<u32>, old: Rgb) -> Option<Rgb> {
        match self.method {
            Method::Exact { part } => drawn(&self.picture, part, at, old),
            Method::Stretched { width, height } => stretched(&self.picture, Cells { columns: source(at.x, Side(width)), lines: source(at.y, Side(height)) }, old),
        }
    }
}

impl Ask for Paint {
    type Reply = ();
}

/// DrawIcon と DrawIconEx の借りる状態。
pub struct View<'a> {
    /// アイコンとカーソル。
    pub cursors: &'a Cursors,
    /// 題名の欄のために作ったアイコン。
    pub made: &'a CaptionIcons,
    /// システムの共有のハンドル。
    pub shared: SharedHandles,
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 描くアイコン `handle` の絵。アイコンでない値は `None` (0 と ERROR_INVALID_CURSOR_HANDLE)。CreateIcon と CopyIcon で作ったもので
/// ないアイコンは、描く絵を Windows で測っていない。
fn picture_of(view: &View<'_>, handle: Hcursor) -> Result<Option<Picture>, Halt> {
    match standing(view.cursors, view.made, view.shared, handle) {
        Standing::Created => Ok(Some(view.cursors.picture(handle).cloned().ok_or(Halt::Broken(Broken::State("作ったアイコンが表に無い")))?)),
        Standing::Nothing => Ok(None),
        Standing::Stock | Standing::Loaded | Standing::Held | Standing::Made | Standing::Cursor => Err(refused(User32Case::UnmeasuredIconPicture)),
    }
}

/// 歩み。
pub type Walk = Result<Step<Paint, ()>, Halt>;

/// 無い DC の答え。
const fn no_dc() -> Walk {
    Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, FALSE)))
}

/// 無いアイコンの答え。
const fn no_icon() -> Walk {
    Ok(Step::Done(Answer::fail(WinError::INVALID_CURSOR_HANDLE, FALSE)))
}

/// DrawIcon と DrawIconEx の一つ。
pub trait Form {
    /// 引数。
    type Args: PortableArgs;

    /// 引数の描く頼み。
    ///
    /// # Errors
    /// 扱わない使い方。
    fn asked(view: &View<'_>, args: Self::Args) -> Walk;
}

/// `DrawIcon(dc, x, y, icon)`。32x32 に [`source`] の区間で引き伸ばして DI_NORMAL と同じに描き TRUE。
pub struct Plain;

/// `DrawIconEx(DC, x, y, アイコン, 幅, 高さ, 段, ブラシ, 旗)`。
pub struct Sizing;

impl Form for Plain {
    type Args = (Hdc, Coord, Coord, Hicon);

    fn asked(view: &View<'_>, (dc, x, y, icon): Self::Args) -> Walk {
        if dc.0 == 0 {
            return no_dc();
        }
        let Some(picture) = picture_of(view, Hcursor(icon.0))? else {
            return no_icon();
        };
        let (width, height) = picture.size().ok_or(refused(User32Case::UnmeasuredIconPicture))?;
        Ok(Step::Ask(Paint { dc: dc.0, x: x.0, y: y.0, size: Size { width: DRAWN, height: DRAWN }, picture, method: Method::Stretched { width, height } }, ()))
    }
}

impl Form for Sizing {
    type Args = (Hdc, Coord, Coord, Hicon, Extent, Extent, Index, Hbrush, Flags);

    fn asked(view: &View<'_>, (dc, x, y, icon, width, height, step, brush, flags): Self::Args) -> Walk {
        if dc.0 == 0 {
            return no_dc();
        }
        let Some(picture) = picture_of(view, Hcursor(icon.0))? else {
            return no_icon();
        };
        let part = part_of(flags.0).ok_or(refused(User32Case::UnmeasuredDrawIcon))?;
        let size = picture.size().ok_or(refused(User32Case::UnmeasuredIconPicture))?;
        let sized = |asked: Extent, own: u32| asked.0 == 0 || asked.0.cast_unsigned() == own;
        if step.0 != 0 || brush.0 != 0 || !sized(width, size.0) || !sized(height, size.1) || (picture == Picture::Folder && part != Part::Normal) {
            return Err(refused(User32Case::UnmeasuredDrawIcon));
        }
        Ok(Step::Ask(Paint { dc: dc.0, x: x.0, y: y.0, size: Size { width: size.0, height: size.1 }, picture, method: Method::Exact { part } }, ()))
    }
}

/// 形 `F` の DrawIcon・DrawIconEx。
pub struct Draw<F>(PhantomData<F>);

impl<F: Form> Operation for Draw<F> {
    type Args = F::Args;
    type State<'a> = View<'a>;
    type Ask = Paint;
    type Next = ();

    fn start(view: View<'_>, args: F::Args) -> Walk {
        F::asked(&view, args)
    }

    fn resume(_: View<'_>, (): (), (): ()) -> Walk {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
