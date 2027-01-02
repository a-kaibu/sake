//! Lock できる色の描く先の面の LockRect と UnlockRect (guest/d3d9rtlock.golden)。

use sake_raster::geom::{Rect, Size};
use sake_winapi::guest::{Guest, Va};
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt};

use super::super::bits::lockable;
use super::super::calling::{Calling, raise_words, read_words, refused, write_words};
use super::super::cases::D3d9Case;
use super::super::image::window::Frame;
use super::super::image::{Hold, Image};
use super::spot::Spot;
use crate::common::{D3D_OK, INVALIDCALL};

/// D3DLOCK_NOOVERWRITE。描く先の面には渡せない。
const LOCK_NOOVERWRITE: u32 = 0x1000;
/// 一つずつ測った旗: 0、READONLY、NOSYSLOCK、DISCARD、DONOTWAIT、NO_DIRTY_UPDATE。どれも窓を書けば面に残る。
const TAKEN: [u32; 6] = [0, 0x10, 0x800, 0x2000, 0x4000, 0x8000];

const fn broken(why: &'static str) -> Halt {
    Halt::Broken(Broken::State(why))
}

fn frame(image: &Image) -> Result<Frame, Halt> {
    Frame::of(Size { width: image.shape.width, height: image.shape.height }).ok_or_else(|| broken("面の窓の大きさ"))
}

/// 出力先に 0 の二語を書いて INVALIDCALL。
fn failed(guest: &mut Guest<'_>, out: Va) -> Result<Answer, Halt> {
    raise_words(guest, out, &[0, 0])?;
    Ok(Answer::new(INVALIDCALL))
}

/// 窓 `base` の面を Lock する。
///
/// # 契約
/// - 前: 面は貸していない @caller
/// - 拒む: 測っていない旗、書けない窓か出力先なら止まる
/// - 後: NOOVERWRITE と面の外へ出る矩形は `out` に 0 の二語を書いて INVALIDCALL。他は窓に今の画素を写し、`out` は行の幅と矩形の左上の画素の番地 @test(super::tests::a_windowed_target_takes_writes_at_unlock)
/// - 失敗: 変えうる objects — 画素を貸した後で止まる
pub(super) fn lock(state: Calling<'_>, spot: Spot, base: Va, (out, rect, flags): (Va, Va, u32)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    if flags == LOCK_NOOVERWRITE {
        return failed(&mut guest, out);
    }
    if !TAKEN.contains(&flags) {
        return Err(refused(D3d9Case::LockFlags));
    }
    let image = spot.image_mut(objects)?;
    let (frame, shape) = (frame(image)?, image.shape);
    let corner = if rect.get() == 0 {
        0
    } else {
        let [left, top, right, bottom] = read_words(&mut guest, rect)?.map(u32::cast_signed);
        let Some(inside) = lockable(&Rect { left, top, right, bottom }, Size { width: shape.width, height: shape.height }) else {
            return failed(&mut guest, out);
        };
        shape.offset(inside, frame.pitch).ok_or_else(|| broken("Lock の左上の画素の位置"))?
    };
    let bits = base.get().checked_add(corner).ok_or_else(|| broken("Lock の左上の画素の番地"))?;
    frame.show(&mut guest, image.pixels.host_mut().ok_or_else(|| broken("窓のある面の画素がホストに無い"))?, base)?;
    write_words(&mut guest, out, &[frame.pitch, bits])?;
    image.hold = Hold::Locked;
    Ok(Answer::new(D3D_OK))
}

/// 窓 `base` の面の Lock を解く。
///
/// # 契約
/// - 拒む: 読めない窓なら止まる
/// - 後: Lock していなければ INVALIDCALL で何も変わらない。他は窓の画素を面が受け取り、D3D_OK @test(super::tests::a_windowed_target_takes_writes_at_unlock)
pub(super) fn unlock(state: Calling<'_>, spot: Spot, base: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let image = spot.image_mut(objects)?;
    let frame = frame(image)?;
    if !image.release_lock() {
        return Ok(Answer::new(INVALIDCALL));
    }
    frame.take(&mut guest, image.pixels.host_mut().ok_or_else(|| broken("窓のある面の画素がホストに無い"))?, base)?;
    Ok(Answer::new(D3D_OK))
}
