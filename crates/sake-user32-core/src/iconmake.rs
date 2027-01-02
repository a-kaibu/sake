//! CreateIconIndirect: ビットマップから、アイコンかカーソルを作る。
//!
//! 規則は全て Windows 実機 (guest/iconmade.golden) で測った。面は写すので、元のビットマップは消してよい。アイコンの熱点は渡した値でなく中央。
//! 色の面が無ければ、マスクの上の半分が AND、残りが XOR の面。白黒でないマスクは、白の画素だけが 1 になる。

use sake_core::end::Case;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::IconInfoIn;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::User32Case;
use crate::cursors::{Cursor, Cursors, Picture, Xor};
use crate::icon::{packed_plane, plane_len};

#[cfg(test)]
mod tests;

/// ビットマップの全体を写した画素。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plane {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 上の行からの画素 (色は 0xAARRGGBB、白黒は白の画素だけが 0 でない)。
    pub pixels: Vec<u32>,
}

/// ビットマップ `handle` の全体を写した画素の頼み。無いハンドルなら `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyBitmap {
    /// ビットマップ。
    pub handle: u32,
    /// 白黒へ写すか (他は画面の色)。
    pub mono: bool,
}

impl Ask for CopyBitmap {
    type Reply = Option<Plane>;
}

/// ICONINFO の欄の、面を写した後に使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// アイコン (他はカーソル)。
    pub icon: bool,
    /// ICONINFO の熱点の x。
    pub x: u32,
    /// ICONINFO の熱点の y。
    pub y: u32,
    /// 色の面 (無ければ 0)。
    pub color: u32,
}

/// 写した面を受けた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// マスクを写した。
    Mask {
        /// ICONINFO の欄。
        asked: Asked,
    },
    /// 色の面を写した。
    Color {
        /// ICONINFO の欄。
        asked: Asked,
        /// 写したマスク。
        mask: Plane,
    },
}

/// CreateIconIndirect の借りる状態。
pub struct View<'a> {
    /// アイコンとカーソル。
    pub cursors: &'a mut Cursors,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 大きさ `mask` のマスクと大きさ `color` の色の面から作る絵の大きさ。
///
/// # 契約
/// - 拒む: 色の面とマスクの大きさが違えば `None` @test(the_extent_follows_the_faces)
/// - 後: 色の面の大きさ。色の面が無ければマスクの幅と、高さの半分 (切り捨て) @test(the_extent_follows_the_faces) @test(sake::guests iconmade::the_default_host_matches_windows)
#[must_use]
pub fn extent(mask: Size<u32>, color: Option<Size<u32>>) -> Option<Size<u32>> {
    match color {
        None => Some(Size { width: mask.width, height: crate::masks::half(mask.height) }),
        Some(color) => (color == mask).then_some(mask),
    }
}

/// 大きさ `size` の絵 (`icon` ならアイコン、他はカーソル) の熱点。`asked` は ICONINFO の熱点。
///
/// # 契約
/// - 後: カーソルなら `asked`、アイコンなら幅と高さの半分 (切り捨て) @test(the_extent_follows_the_faces) @test(sake::guests iconmade::the_default_host_matches_windows)
#[must_use]
pub const fn hot_spot(icon: bool, asked: Point<u32>, size: Size<u32>) -> Point<i32> {
    let (x, y) = if icon { (crate::masks::half(size.width), crate::masks::half(size.height)) } else { (asked.x, asked.y) };
    Point { x: x.cast_signed(), y: y.cast_signed() }
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 写した面 `mask` (と色の面 `color`) からアイコンかカーソルを作る。
fn make(cursors: &mut Cursors, asked: Asked, mask: &Plane, color: Option<Plane>) -> Result<Step<CopyBitmap, Next>, Halt> {
    let of = |plane: &Plane| Size { width: plane.width, height: plane.height };
    let Some(size) = extent(of(mask), color.as_ref().map(of)) else {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    };
    let mut and = packed_plane(&mask.pixels, of(mask));
    let under = and.split_off(plane_len(size).min(and.len()));
    let odd = color.is_none() && crate::masks::is_odd(mask.height);
    let hot = hot_spot(asked.icon, Point { x: asked.x, y: asked.y }, size);
    let xor = color.map(|color| Xor::Solid(color.pixels)).absent(Absent::Unset, Xor::Mono(under));
    let made = Cursor { hot: (hot.x, hot.y), size: (size.width, size.height), and, xor, odd };
    let handle = if asked.icon { cursors.create_icon(Picture::Indirect(made)) } else { cursors.insert(made) };
    Ok(Step::Done(Answer::new(handle.ok_or(refused(User32Case::CursorHandlesExhausted))?.0)))
}

/// 一覧の画像から作るアイコンの面。
pub struct Faces {
    /// 白黒のマスク。
    pub mask: Plane,
    /// 色の面。マスクと同じ大きさ。
    pub color: Plane,
}

/// 面 `faces` のアイコンを作る (熱点は中央)。ハンドルが尽きれば `None`。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 色の面の大きさのアイコン。熱点は幅と高さの半分 (切り捨て) @test(an_icon_from_the_faces_is_centred) @test(sake::guests imagereplace::the_default_host_matches_windows)
pub fn listed_icon(cursors: &mut Cursors, Faces { mask, color }: Faces) -> Option<u32> {
    let size = Size { width: color.width, height: color.height };
    let and = packed_plane(&mask.pixels, size);
    let hot = hot_spot(true, Point { x: 0, y: 0 }, size);
    let made = Cursor { hot: (hot.x, hot.y), size: (size.width, size.height), and, xor: Xor::Solid(color.pixels), odd: false };
    cursors.create_icon(Picture::Indirect(made)).map(|handle| handle.0)
}

/// `CreateIconIndirect`。面を写した新しいアイコン (fIcon が 0 ならカーソル) のハンドルを返し、最後のエラーは変えない。マスクが NULL か
/// 無いハンドル、色の面が無いハンドルなら NULL (最後のエラーは変えない)。大きさが違えば NULL と ERROR_INVALID_PARAMETER。
pub struct CreateIconIndirect;

impl Operation for CreateIconIndirect {
    type Args = (IconInfoIn,);
    type State<'a> = View<'a>;
    type Ask = CopyBitmap;
    type Next = Next;

    fn start(mut view: View<'_>, (info,): (IconInfoIn,)) -> Result<Step<CopyBitmap, Next>, Halt> {
        let mut bytes = vec![0; info.size().ok_or(refused(User32Case::UnreadableIconInfo))?];
        refuse_fault(view.guest.read_into(info.at(), &mut bytes), User32Case::UnreadableIconInfo)?;
        let bytes = info.narrowed(bytes).map_err(|_| refused(User32Case::UnreadableIconInfo))?;
        let mut words = [0u32; 5];
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [icon, x, y, mask, color] = words;
        let asked = Asked { icon: icon != 0, x, y, color };
        Ok(Step::Ask(CopyBitmap { handle: mask, mono: true }, Next::Mask { asked }))
    }

    fn resume(view: View<'_>, next: Next, reply: Option<Plane>) -> Result<Step<CopyBitmap, Next>, Halt> {
        let Some(copied) = reply else {
            return Ok(Step::Done(Answer::new(0)));
        };
        match next {
            Next::Mask { asked } if asked.color != 0 => Ok(Step::Ask(CopyBitmap { handle: asked.color, mono: false }, Next::Color { asked, mask: copied })),
            Next::Mask { asked } => make(view.cursors, asked, &copied, None),
            Next::Color { asked, mask } => make(view.cursors, asked, &mask, Some(copied)),
        }
    }
}
