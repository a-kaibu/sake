//! 資源の像の DIB から作るアイコンとカーソル: CreateIconFromResource・CreateIconFromResourceEx (guest/iconres.golden)。
//!
//! 像は幅の 2 倍の高さの BITMAPINFOHEADER の DIB (色の表、XOR の面、AND の面、下の行から)。カーソルは前に熱点の 2 語がある。
//! 作る大きさは求めた幅と高さで、0 は 32。AND の面と白黒の XOR の面は、伸びる軸は画素の中央を選び、縮む軸は畳まれる画素を AND する。
//! 色の面は 32 ビットの DIB なら comctl32 のアイコンと同じ伸縮 ([`fitted`])、他は画素の中央を選ぶ。

mod dib;
mod scale;
mod sized;
#[cfg(test)]
mod tests;

use sake_geom::Size;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;

pub use dib::{Header, header};
pub use scale::{Desired, made};
pub use sized::{Group, Wanted, choose, sized};

/// LR_MONOCHROME。
const MONOCHROME: u32 = 1;
/// LR_DEFAULTSIZE と LR_SHARED (測った答えは旗の無いときと同じ)。
const SAME_AS_NONE: u32 = 0x8040;
/// 受ける版。
const VERSIONS: core::ops::RangeInclusive<u32> = 0x0002_0000..=0x0003_0000;
/// 版の範囲の中で測った値。
const MEASURED_VERSIONS: [u32; 2] = [0x0002_0000, 0x0003_0000];
/// 像の幅と、作る大きさの一辺の上限。
pub const SIDE_LIMIT: u32 = 256;
/// BITMAPINFOHEADER の大きさ。
const INFO_LEN: u32 = 40;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(sake_core::end::Case::from(case))
}

/// 作ったアイコンかカーソルの像。
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    /// ホットスポット。
    pub hot: sake_geom::Point<i32>,
    /// 幅と高さ。
    pub size: Size<u32>,
    /// AND の面 (上の行から、2 バイトの境)。
    pub and: Vec<u8>,
    /// XOR の面。
    pub xor: Plane,
}

/// 作った像の XOR の面 (上の行から)。
#[derive(Debug, PartialEq, Eq)]
pub enum Plane {
    /// 白黒 (2 バイトの境)。
    Mono(Vec<u8>),
    /// 画素ごとの 0x00RRGGBB。
    Color(Vec<u32>),
    /// 画素ごとの 0xAARRGGBB。
    Alpha(Vec<u32>),
}

/// 作った像を置く表。
pub trait Icons {
    /// `made` を置いてハンドルを返す。`icon` ならアイコン、他はカーソル。ハンドルが尽きれば `None`。
    fn keep(&mut self, icon: bool, made: Made) -> Option<u32>;
}

/// 借りる状態。
pub struct View<'a> {
    /// アイコンとカーソルの表。
    pub icons: &'a mut dyn Icons,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 呼び出し。
struct Call {
    bits: Va,
    len: u32,
    icon: bool,
    version: u32,
    desired: Desired,
    flags: u32,
}

fn create(mut view: View<'_>, call: Call) -> Result<Answer, Halt> {
    if !VERSIONS.contains(&call.version) {
        return Ok(Answer::new(0));
    }
    if !MEASURED_VERSIONS.contains(&call.version) {
        return Err(refused(User32Case::CursorImageForm));
    }
    if call.flags & !(MONOCHROME | SAME_AS_NONE) != 0 {
        return Err(refused(User32Case::CursorImageForm));
    }
    let skipped = if call.icon { 0 } else { 4 };
    let Some(len) = call.len.checked_sub(skipped).filter(|len| *len >= INFO_LEN) else { return Ok(Answer::new(0)) };
    let hot = if call.icon {
        (0, 0)
    } else {
        let [a, b, c, d] = view.guest.read(call.bits)?;
        (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
    };
    let at = call.bits.wrapping_add(skipped);
    let head: [u8; 40] = view.guest.read(at)?;
    let Some(header) = header(&head).map_err(refused)? else { return Ok(Answer::new(0)) };
    if header.needed() > len {
        return Ok(Answer::new(0));
    }
    let mut dib = vec![0; usize::try_from(header.needed()).map_err(|core::num::TryFromIntError { .. }| refused(User32Case::CursorImageForm))?];
    view.guest.read_into(at, &mut dib)?;
    let monochrome = call.flags & MONOCHROME != 0;
    let made = made(&dib, header, call.desired, monochrome).map_err(refused)?;
    let hot = if call.icon { (made.size.width / 2, made.size.height / 2) } else { scale::moved(hot, header.side, made.size) };
    let stretched = !matches!(made.xor, Plane::Mono(_)) && made.size != Size { width: header.side, height: header.side };
    let hot = sake_geom::Point { x: hot.0.cast_signed(), y: hot.1.cast_signed() };
    let handle = view.icons.keep(call.icon, Made { hot, ..made }).ok_or(refused(User32Case::CursorHandlesExhausted))?;
    // 色の面を伸縮すると、最後のエラーが ERROR_INVALID_HANDLE になる。
    Ok(if stretched { Answer::fail(WinError::INVALID_HANDLE, handle) } else { Answer::new(handle) })
}

/// `CreateIconFromResource(像, 大きさ, アイコンか, 版)`。
///
/// # 契約
/// - 拒む: [`header`] と [`made`] の拒む像、読めない番地、尽きたハンドルは `Halt`
/// - 後: 大きさ 0x0 と旗 0 の [`create_icon_from_resource_ex`] と同じ @test(sake::guests iconres::the_default_host_matches_windows) @test(only_whole_images_become_handles)
pub fn create_icon_from_resource(view: View<'_>, (bits, len, icon, version): (Va, Number, Number, Number)) -> Result<Answer, Halt> {
    create(view, Call { bits, len: len.0, icon: icon.0 != 0, version: version.0, desired: Desired(Size { width: 0, height: 0 }), flags: 0 })
}

/// `CreateIconFromResourceEx(像, 大きさ, アイコンか, 版, 幅, 高さ, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない版と旗、[`header`] と [`made`] の拒む像、読めない番地、尽きたハンドルは `Halt`
/// - 後: 版が 0x20000 から 0x30000 の外、像に足りない大きさ、BITMAPINFOHEADER でない見出しは NULL (最後のエラーは変えない)。他は新しいハンドル。色の面を伸縮したら最後のエラーは ERROR_INVALID_HANDLE @test(sake::guests iconres::the_default_host_matches_windows) @test(only_whole_images_become_handles)
pub fn create_icon_from_resource_ex(view: View<'_>, (bits, len, icon, version, width, height, flags): (Va, Number, Number, Number, Number, Number, Flags)) -> Result<Answer, Halt> {
    let desired = Desired(Size { width: width.0, height: height.0 });
    create(view, Call { bits, len: len.0, icon: icon.0 != 0, version: version.0, desired, flags: flags.0 })
}
