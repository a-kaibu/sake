//! GetIconInfo: カーソルとアイコンの熱点と面を、新しいビットマップに写し取る。
//!
//! 規則は全て Windows 実機 (guest/iconinfo.golden) で測った。白黒のカーソルは AND の面の下に XOR の面を続けた高さ二倍の
//! hbmMask だけで、hbmColor は NULL。色のカーソルは AND の面の hbmMask と、上の 8 ビットが 0 の 32 ビットの hbmColor。
//! アルファを持つカーソル (guest/d3d8cursor.golden) の hbmColor は、画素のアルファも持つ。
//! CreateIconIndirect の絵 (guest/iconmade.golden) も、渡した面の行の数と、色の面の上の 8 ビットを保つ。
//! 呼ぶたびに別のビットマップで、消すのは呼び出し側。矢印 (IDC_ARROW) の色の面は Windows の絵なので大きさだけを持つ。

use sake_core::end::{Broken, Case};
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::surface::Rgb;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::args::Hicon;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::IconInfoOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use crate::captionicons::CaptionIcons;
use crate::cases::User32Case;
use crate::cursors::{ARROW, Cursor, Cursors, Hcursor, Picture, Xor};
use crate::cursors::calls::SharedHandles;
use crate::icon::{expanded, plane_len, tinted};
use crate::iconres::{Desired, Made, header, made};

#[cfg(test)]
mod tests;

/// カーソルの面を写すのに読む状態。
pub struct Reading<'a> {
    /// カーソルとアイコン。
    pub cursors: &'a Cursors,
    /// 題名の欄のために作ったアイコン。
    pub made: &'a CaptionIcons,
    /// システムの共有のハンドル。
    pub shared: SharedHandles,
    /// IDC_ARROW の共有のハンドル。
    pub arrow: Hcursor,
}

/// GetIconInfo の借りる状態。
pub struct View<'a> {
    /// 読む状態。
    pub reading: Reading<'a>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// システムの矢印の幅と高さ (画素)。
const ARROW_SIDE: u32 = 32;
/// システムの矢印の大きさ。
const ARROW_SIZE: Size<u32> = Size { width: ARROW_SIDE, height: ARROW_SIDE };
/// 矢印の AND の面の、上から 19 行。残りの行は全て 1 (guest/iconinfo.golden の arrow)。
const ARROW_MASK: [[u8; 4]; 19] = [
    [0x3F, 0xFF, 0xFF, 0xFF],
    [0x1F, 0xFF, 0xFF, 0xFF],
    [0x0F, 0xFF, 0xFF, 0xFF],
    [0x07, 0xFF, 0xFF, 0xFF],
    [0x03, 0xFF, 0xFF, 0xFF],
    [0x01, 0xFF, 0xFF, 0xFF],
    [0x00, 0xFF, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x00, 0x3F, 0xFF, 0xFF],
    [0x00, 0x1F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x08, 0x3F, 0xFF, 0xFF],
    [0x18, 0x3F, 0xFF, 0xFF],
    [0xFC, 0x3F, 0xFF, 0xFF],
    [0xFC, 0x3F, 0xFF, 0xFF],
];

/// 写し取った面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Colors {
    /// 白黒のカーソル: hbmColor は NULL。
    None,
    /// 色の面の画素と、アルファを持つカーソルなら各画素の上の 8 ビット。
    Drawn(Pixels),
    /// Windows の絵。
    Artwork,
}

/// GetIconInfo の答えの元。
#[derive(Debug, PartialEq, Eq)]
pub struct Planes {
    /// アイコンか (カーソルなら偽)。
    icon: bool,
    /// ホットスポット。
    hot: sake_geom::Point<i32>,
    /// カーソルの幅と高さ。
    pub size: Size<u32>,
    /// hbmMask の高さ (白黒は AND と XOR の面を合わせたもの)。
    tall: u32,
    /// hbmMask の画素。
    pub mask: Vec<Rgb>,
    /// hbmColor の中身。
    pub colors: Colors,
}

/// 作ったカーソル `cursor` の写し。
///
/// # 契約
/// - 後: 白黒は AND の画素の後に XOR の画素、色のカーソルは AND の画素と色。アルファを持つカーソルの色は上の 8 ビットも持つ @test(sake::guests d3d8cursor::the_default_host_matches_windows) @test(sake::guests iconinfo::the_default_host_matches_windows) @test(a_mono_cursor_stacks_its_planes)
fn planes_of(cursor: &Cursor) -> Planes {
    let Size { width, height } = cursor.size;
    let mut tall = height;
    let mut mask = expanded(&cursor.and, Size { width, height });
    let colors = match &cursor.xor {
        Xor::Mono(xor) => {
            let rows = crate::masks::Grown { base: height, by: u32::from(cursor.odd) }.total();
            tall = crate::masks::Grown { base: height, by: rows }.total();
            mask.extend(expanded(xor, Size { width, height: rows }));
            Colors::None
        }
        Xor::Color(texels) => Colors::Drawn(Pixels { colors: tinted(texels), spare: None }),
        Xor::Solid(texels) => Colors::Drawn(Pixels { colors: tinted(texels), spare: Some(texels.iter().map(|texel| texel.to_be_bytes()[0]).collect()) }),
    };
    Planes { icon: false, hot: cursor.hot, size: cursor.size, tall, mask, colors }
}

/// システムの矢印の写し。
///
/// # 契約
/// - 後: 熱点 (0, 0)、32x32 の AND の画素、Windows の絵の色の面 @test(sake::guests iconinfo::the_default_host_matches_windows)
fn arrow() -> Planes {
    let mut plane = ARROW_MASK.concat();
    plane.resize(plane_len(ARROW_SIZE), 0xFF);
    Planes { icon: false, hot: sake_geom::Point { x: 0, y: 0 }, size: Size { width: ARROW_SIDE, height: ARROW_SIDE }, tall: ARROW_SIDE, mask: expanded(&plane, ARROW_SIZE), colors: Colors::Artwork }
}

/// ハンドル `handle` のカーソルの写し。
///
/// # 契約
/// - 拒む: 始めの今のカーソル、IDC_ARROW でないシステムのカーソル、像を読んでいないアイコン、消える印のついたカーソルは、その違い @test(undrawn_pictures_are_refused)
/// - 後: 作ったカーソルか CreateIconIndirect のアイコンか資源のカーソルか矢印ならその写し、無いハンドルなら `None` @test(sake::guests iconinfo::the_default_host_matches_windows)
pub fn copied(view: &Reading<'_>, handle: Hcursor) -> Result<Option<Planes>, User32Case> {
    if view.cursors.doomed.contains(&handle) {
        return Err(User32Case::UncreatedOrDyingCursor);
    }
    if let Some(cursor) = view.cursors.drawn(handle) {
        return Ok(Some(planes_of(cursor)));
    }
    if let Some(Picture::Indirect(icon)) = view.cursors.picture(handle) {
        return Ok(Some(Planes { icon: true, ..planes_of(icon) }));
    }
    if handle == view.arrow {
        return Ok(Some(arrow()));
    }
    if handle == ARROW || view.shared.icons.contains(handle) || view.shared.cursors.contains(handle) || view.cursors.undrawn(handle) || view.made.is_made(handle.0) {
        return Err(User32Case::SystemCursorPlanes);
    }
    Ok(None)
}

/// ハンドル `handle` の、画像の並びが読む写し。CreateIcon の白黒のアイコンは AND の面と XOR の面を重ね、他は [`copied`]。
///
/// # 契約
/// - 拒む: [`copied`] の拒むもの。ただし消える印の無い CreateIcon のアイコンは拒まない @test(a_created_icon_is_listed_but_not_shown_by_get_icon_info)
/// - 後: CreateIcon のアイコンは hbmColor の無いアイコンの写し @proptest(a_listed_created_icon_stacks_both_planes) @test(sake::guests tabicon::the_default_host_matches_windows)
pub fn listed(view: &Reading<'_>, handle: Hcursor) -> Result<Option<Planes>, User32Case> {
    if !view.cursors.doomed.contains(&handle) && let Some(Picture::Mono(mono)) = view.cursors.picture(handle) {
        let [and, xor] = mono.planes.clone();
        let stacked = planes_of(&Cursor { hot: sake_geom::Point { x: 0, y: 0 }, size: mono.size, and, xor: Xor::Mono(xor), odd: false });
        return Ok(Some(Planes { icon: true, ..stacked }));
    }
    copied(view, handle)
}

/// 読み込んだ資源のアイコン (LoadIcon・LoadImage の共有ハンドル) の写し。`image` はその大きさに選んだ RT_ICON の内容で、幅と高さが
/// `side` のアイコンは CreateIconFromResourceEx と同じに作る (Windows 実機 guest/listresicon.golden)。
///
/// # 契約
/// - 拒む: BITMAPINFOHEADER の DIB でない像と、[`made`] の拒むもの @test(a_short_image_is_refused)
/// - 後: 熱点が中央の、幅と高さが `side` のアイコンの写し @proptest(a_resource_icon_is_listed_at_the_asked_side)
pub fn resource(image: &[u8], side: u32) -> Result<Planes, User32Case> {
    let form = User32Case::CursorImageForm;
    let head: [u8; 40] = image.get(..40).and_then(|head| head.try_into().ok()).ok_or(form)?;
    let header = header(&head)?.ok_or(form)?;
    let made = made(image, header, Desired(Size { width: side, height: side }), false)?;
    let hot = sake_geom::Point { x: (made.size.width / 2).cast_signed(), y: (made.size.height / 2).cast_signed() };
    let cursor = Cursor::from(Made { hot, ..made });
    Ok(Planes { icon: true, ..planes_of(&cursor) })
}

/// 写し取った面からビットマップを作る頼み。答えは hbmMask と hbmColor (白黒のカーソルは 0)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MakeBitmaps {
    /// 幅。
    pub width: u32,
    /// hbmColor の高さ。
    pub height: u32,
    /// hbmMask の高さ。
    pub tall: u32,
    /// hbmMask の画素。
    pub mask: Vec<Rgb>,
    /// hbmColor の中身。
    pub colors: Colors,
}

impl Ask for MakeBitmaps {
    type Reply = [u32; 2];
}

/// ビットマップを作った後に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Writing {
    info: IconInfoOut,
    icon: bool,
    hot: sake_geom::Point<i32>,
}

/// `GetIconInfo`。ICONINFO にアイコンなら 1、カーソルなら 0 の印、熱点、新しい hbmMask と hbmColor (白黒のカーソルは NULL) を
/// 書いて TRUE。最後のエラーは変えない。無いハンドルは何も書かずに ERROR_INVALID_CURSOR_HANDLE で FALSE。
pub struct GetIconInfo;

impl Operation for GetIconInfo {
    type Args = (Hicon, IconInfoOut);
    type State<'a> = View<'a>;
    type Ask = MakeBitmaps;
    type Next = Writing;

    fn start(view: View<'_>, (icon, info): (Hicon, IconInfoOut)) -> Result<Step<MakeBitmaps, Writing>, Halt> {
        let found = copied(&view.reading, Hcursor(icon.0)).map_err(|case| Halt::Refused(Case::from(case)))?;
        let Some(Planes { icon, hot, size: Size { width, height }, tall, mask, colors }) = found else {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_CURSOR_HANDLE, FALSE)));
        };
        Ok(Step::Ask(MakeBitmaps { width, height, tall, mask, colors }, Writing { info, icon, hot }))
    }

    fn resume(mut view: View<'_>, Writing { info, icon, hot }: Writing, [mask, color]: [u32; 2]) -> Result<Step<MakeBitmaps, Writing>, Halt> {
        let words = [u32::from(icon), hot.x.cast_unsigned(), hot.y.cast_unsigned(), mask, color];
        let narrow: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let bytes = info.encoded(&narrow).map_err(|_| Halt::Broken(Broken::State("ICONINFO の幅を変えられない")))?;
        refuse_fault(view.guest.write(info.at(), &bytes), User32Case::UnwritableOut)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
