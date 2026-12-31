//! CreateIconIndirect: ビットマップから、アイコンかカーソルを作る。
//!
//! 規則は全て Windows 実機 (guest/iconmade.golden) で測った。面は写すので、元のビットマップは消してよい。アイコンの熱点は渡した値でなく中央。
//! 色の面が無ければ、マスクの上の半分が AND、残りが XOR の面。白黒でないマスクは、白の画素だけが 1 になる。

use sake_num::{Absent, OrAbsent};
use super::User;
use super::cursor::{Cursor, Cursors, Xor};
use sake::win::step::Guest as Caller;
use sake_user32_core::iconres::{Icons, Made, Plane, View, create_icon_from_resource, create_icon_from_resource_ex};
use sake_user32_core::icon::{packed_plane, plane_len};
use super::picture::Picture;
use crate::cases::User32Case;
use sake::end::{End, Unsupported};
use sake::win::portable::IconInfoIn;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::geom::Size;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::draw::Grain;

/// アイコンを作る関数。
pub static APIS: [Api; 3] = [
    row!(User32, "CreateIconIndirect", portable create_icon_indirect),
    row!(User32, "CreateIconFromResource", pure(makers) create_icon_from_resource),
    row!(User32, "CreateIconFromResourceEx", pure(makers) create_icon_from_resource_ex),
];

impl Icons for Cursors {
    fn keep(&mut self, icon: bool, made: Made) -> Option<u32> {
        let xor = match made.xor {
            Plane::Mono(plane) => Xor::Mono(plane),
            Plane::Color(colors) => Xor::Color(colors),
            Plane::Alpha(colors) => Xor::Solid(colors),
        };
        let cursor = Cursor { hot: made.hot, size: made.size, and: made.and, xor, odd: false };
        let handle = if icon { self.create_icon(Picture::Indirect(cursor)) } else { self.insert(cursor) };
        handle.map(|handle| handle.0)
    }
}

/// 資源の像から作る関数の借りる状態。
fn makers<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    View { icons: &mut user.cursors, guest: Caller::new(env, process) }
}

/// 大きさ `mask` のマスクと大きさ `color` の色の面から作る絵の大きさ。
///
/// # 契約
/// - 拒む: 色の面とマスクの大きさが違えば `None`
/// - 後: 色の面の大きさ。色の面が無ければマスクの幅と、高さの半分 (切り捨て) @kani(user_icon_extent) @test(sake::guests iconmade::the_default_host_matches_windows)
#[flux_rs::spec(fn((u32, u32), Option<(u32, u32)>) -> Option<(u32, u32)>)]
const fn extent(mask: (u32, u32), color: Option<(u32, u32)>) -> Option<(u32, u32)> {
    match color {
        None => Some((mask.0, sake_user32_core::masks::half(mask.1))),
        Some((width, height)) => if width == mask.0 && height == mask.1 { Some(mask) } else { None },
    }
}

/// 大きさ `size` の絵 (`icon` ならアイコン、他はカーソル) の熱点。`asked` は ICONINFO の熱点。
///
/// # 契約
/// - 後: カーソルなら `asked`、アイコンなら幅と高さの半分 (切り捨て) @kani(user_icon_extent) @test(sake::guests iconmade::the_default_host_matches_windows)
#[flux_rs::spec(fn(bool, (u32, u32), (u32, u32)) -> (i32, i32))]
const fn hot_spot(icon: bool, asked: (u32, u32), size: (u32, u32)) -> (i32, i32) {
    let (x, y) = if icon { (sake_user32_core::masks::half(size.0), sake_user32_core::masks::half(size.1)) } else { asked };
    (x.cast_signed(), y.cast_signed())
}

/// `CreateIconIndirect(ICONINFO)`。
///
/// # 契約
/// - 拒む: 読めない ICONINFO、ビットマップでないハンドルなど写せない面、尽きたハンドルは `End`
/// - 後: 面を写した新しいアイコン (fIcon が 0 ならカーソル) のハンドル。最後のエラーは変えない。マスクが NULL か無いハンドル、色の面が無いハンドルなら NULL (最後のエラーは変えない)。大きさが違えば NULL と ERROR_INVALID_PARAMETER @test(sake::guests iconmade::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (IconInfoIn,)) -> Result<Reply, End>)]
fn create_icon_indirect(ctx: &mut Ctx<'_, '_, User>, (info,): (IconInfoIn,)) -> Result<Reply, End> {
    const API: &str = "CreateIconIndirect";
    let mut bytes = vec![0; info.size().ok_or(unsupported(API, User32Case::UnreadableIconInfo))?];
    abi::read_into(ctx.core().process, ctx.env(), info.at(), &mut bytes).or_unsupported(API, User32Case::UnreadableIconInfo)?;
    let bytes = info.narrowed(bytes).map_err(|lost| End::Unsupported(Unsupported::Wide { api: API, lost }))?;
    let mut words = [0u32; 5];
    for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let [icon, x, y, mask, color] = words;
    let Some(mask) = super::needs::copied_bitmap(ctx, API, Hgdi(mask), Grain::Mono)? else { return Ok(Reply::Return(0)) };
    let color = if color == 0 {
        None
    } else {
        let Some(color) = super::needs::copied_bitmap(ctx, API, Hgdi(color), Grain::Screen)? else { return Ok(Reply::Return(0)) };
        Some(color)
    };
    let Some(size) = extent(mask.size, color.as_ref().map(|color| color.size)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let icon = icon != 0;
    let mut and = packed_plane(&mask.pixels, Size { width: mask.size.0, height: mask.size.1 });
    let under = and.split_off(plane_len(Size { width: size.0, height: size.1 }).min(and.len()));
    let odd = color.is_none() && sake_user32_core::masks::is_odd(mask.size.1);
    let made = Cursor { hot: hot_spot(icon, (x, y), size), size, and, xor: color.map(|color| Xor::Solid(color.pixels)).absent(Absent::Unset, Xor::Mono(under)), odd };
    let cursors = &mut ctx.dll_mut().cursors;
    let handle = if icon { cursors.create_icon(Picture::Indirect(made)) } else { cursors.insert(made) };
    let handle = handle.ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(handle.0))
}

#[cfg(kani)]
mod proofs;
