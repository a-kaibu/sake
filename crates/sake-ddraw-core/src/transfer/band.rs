//! 面の画素の帯: ゲストのメモリから読み書きする行の列。

use sake_raster::geom::Point;
use sake_raster::surface::blit::{Source, Transfer};
use sake_raster::surface::plane::{Plane, Rect};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::objects::Table;
use crate::surface::Surface;

/// 面の矩形の行の帯: 帯の先頭の番地、帯の並び、帯の中の矩形、内容。
#[derive(Debug)]
pub struct Band {
    /// 帯を読んだ面。書き戻すと、主面なら画面に見せる。
    pub surface: u32,
    /// 帯の先頭の番地。
    pub addr: u32,
    /// 帯の並び。
    pub plane: Plane,
    /// 帯の中の矩形。
    pub rect: Rect,
    /// 内容。
    pub bytes: Vec<u8>,
}

/// オフスクリーン面の画素の番地。
///
/// # Errors
///
/// 画素を持たない主面なら扱わない使い方。
pub fn pixels_of(surface: &Surface) -> Result<u32, Halt> {
    surface.backing.map(|backing| backing.pixels).ok_or(Halt::Refused(DdrawCase::PrimaryDirectAccess.into()))
}

impl Band {
    /// 面 `id` の矩形の行の帯の場所。内容は空。
    ///
    /// # Errors
    ///
    /// 主面か、面の外の帯なら止まる。
    pub fn locate((id, surface): (u32, &Surface), rect: Rect) -> Result<Band, Halt> {
        let pixels = pixels_of(surface)?;
        let top = u32::try_from(rect.top).map_err(|_| broken("帯の上"))?;
        let bottom = u32::try_from(rect.bottom).map_err(|_| broken("帯の下"))?;
        let (addr, plane) = surface.plane.band_from(pixels, top..bottom).ok_or(broken("面の外の帯"))?;
        let rect = rect.moved_back(Point { x: 0, y: rect.top }).ok_or(broken("帯の中の矩形"))?;
        Ok(Band { surface: id, addr, plane, rect, bytes: Vec::new() })
    }
}

/// 面 `id` の矩形の行の帯を読む。
pub(crate) fn read(state: &mut Surfaces<'_>, id: u32, rect: Rect) -> Result<Band, Halt> {
    read_from(state.table, &mut state.guest, id, rect)
}

/// 表とメモリを別々に借りて [`read`]。
pub(crate) fn read_from(table: &Table, guest: &mut Guest<'_>, id: u32, rect: Rect) -> Result<Band, Halt> {
    let mut band = Band::locate((id, table.surface(id)?), rect)?;
    let length = usize::try_from(band.plane.bytes()).map_err(|_| broken("帯の長さ"))?;
    band.bytes = guest.read_vec(Va::new(band.addr), length).map_err(|_| broken("面の画素を読めない"))?;
    Ok(band)
}

/// 帯のバイト列をその番地へ書く。
pub(crate) fn write(state: &mut Surfaces<'_>, band: &Band) -> Result<(), Halt> {
    state.guest.write(Va::new(band.addr), &band.bytes).map_err(|_| broken("面の画素へ書けない"))
}

/// 転送元の矩形の帯と、そのすぐ前の 3 バイト。
pub(super) struct Origin {
    pub(super) band: Band,
    pub(super) lead: [u8; 3],
}

impl Origin {
    /// 転送に渡す形。
    pub(super) fn source(&self) -> Source<'_> {
        Source { bytes: &self.band.bytes, plane: self.band.plane, lead: self.lead }
    }
}

/// 転送元の面 `id` の、転送の読む画素を読む。
pub(super) fn read_origin(state: &mut Surfaces<'_>, id: u32, transfer: Transfer) -> Result<Origin, Halt> {
    let band = read(state, id, transfer.from)?;
    let mut lead = [0u8; 3];
    if transfer.within.extra > 0 && transfer.from.top > 0 {
        let at = band.addr.checked_sub(3).ok_or(broken("帯の前の番地"))?;
        lead.copy_from_slice(&state.read(Va::new(at), 3)?);
    }
    Ok(Origin { band, lead })
}
