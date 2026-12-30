//! 装置の状態に値を据えることと、場面の BeginScene・EndScene。据える方法と読む方法は [`numbered`]・[`constants`]・[`vertex`]。
//!
//! 据えた資源は、参照が 0 になっても据えている間は中身が残り、外したときに消える ([`crate::common::lives::pin`])。
//! 実機 (guest/d3d9state.golden): BeginScene と EndScene は組で、入れ子にも、始めずに終えることもできない (D3DERR_INVALIDCALL)。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calling::{Calling, device_mut, stopped};
use super::object::{Kind, Private};
use super::state::{Key, Words};
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

pub mod bind;
pub mod blocks;
pub mod constants;
pub mod fixed;
pub mod numbered;
pub mod pipeline;
pub mod shaders;
pub mod vertex;

#[cfg(test)]
mod tests;

/// 装置 `device` の状態 `key` に値 `words` を据える。ブロックを記録しているときは装置の値を変えず、ブロックに足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ止まる
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外し、消えた物を返す @test(tests::a_bound_object_is_held_until_replaced)
/// - 失敗: 変えうる objects — 値のオブジェクトを留めた後で、装置でなくて止まる
pub fn set_value(objects: &mut Table<Kind, Private>, device: u32, key: Key, words: Words) -> Result<Cleanup<Va>, Halt> {
    if let Some(object) = key.held(&words) {
        pin(objects, object).map_err(stopped)?;
    }
    match device_mut(objects, device)?.state.put(key, words) {
        Some(object) => unpin(objects, object).map_err(stopped),
        None => Ok(Cleanup::default()),
    }
}

/// 装置 `device` の状態 `key` を最初の値に戻す。
///
/// # 契約
/// - 拒む: 装置でないか、前の値の持つオブジェクトを消せなければ止まる
/// - 後: 据えた値が無く、前の値の持つオブジェクトの留めを外し、消えた物を返す @test(tests::a_bound_object_is_held_until_replaced)
pub(crate) fn clear_value(objects: &mut Table<Kind, Private>, device: u32, key: Key) -> Result<Cleanup<Va>, Halt> {
    match device_mut(objects, device)?.state.clear(key) {
        Some(object) => unpin(objects, object).map_err(stopped),
        None => Ok(Cleanup::default()),
    }
}

/// 場面の中かを `inside` へ変える。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 既に `inside` なら変わらず INVALIDCALL、他は `inside` で D3D_OK @test(tests::scenes_come_in_pairs)
fn turn_scene(objects: &mut Table<Kind, Private>, this: u32, inside: bool) -> Result<Answer, Halt> {
    let state = &mut device_mut(objects, this)?.state;
    let before = std::mem::replace(&mut state.scene, inside);
    Ok(Answer::new(if before == inside { INVALIDCALL } else { D3D_OK }))
}

/// IDirect3DDevice9::BeginScene。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 場面の中。既に中なら INVALIDCALL @test(tests::scenes_come_in_pairs)
pub fn begin_scene(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    turn_scene(state.objects, this.0, true)
}

/// IDirect3DDevice9::EndScene。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 場面の外。既に外なら INVALIDCALL @test(tests::scenes_come_in_pairs)
pub fn end_scene(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    turn_scene(state.objects, this.0, false)
}
