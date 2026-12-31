//! 他の DLL が持つ、メモリの上の流れの位置・中身・参照。
//!
//! 流れの方法を呼んだ順はゲストから見えないので、結果 (位置と参照の数) だけを実機に合わせる。

use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::calls::{Streams, take_bytes};
use super::streams::MemStreams;
pub use super::streams::Dropped;

impl MemStreams {
    /// 流れ `this` の位置。メモリの上の流れでなければ `None`。
    ///
    /// # Errors
    ///
    /// 流れの中身の記録が無ければ壊れている。
    pub fn position_of(&self, this: ComObject) -> Result<Option<u32>, Halt> {
        if !self.holds(this.0) {
            return Ok(None);
        }
        Ok(Some(self.now(this.0)?.position))
    }

    /// 流れ `this` の位置を `position` にする。
    ///
    /// # Errors
    ///
    /// メモリの上の流れでなければ扱わない。
    pub fn move_to(&mut self, this: ComObject, position: u32) -> Result<(), Halt> {
        self.seek_to(this.0, position)
    }

    /// 流れ `this` の参照を一つ増やす。
    ///
    /// # Errors
    ///
    /// メモリの上の流れでないか、数があふれれば扱わない。
    pub fn retain(&mut self, this: ComObject) -> Result<(), Halt> {
        self.add_ref(this.0).map(|_| ())
    }

    /// 流れ `this` の参照を一つ減らし、0 になれば流れを消して、返す物を知らせる。
    ///
    /// # Errors
    ///
    /// メモリの上の流れでなければ扱わない。
    pub fn let_go(&mut self, this: ComObject) -> Result<Dropped, Halt> {
        self.release(this.0)
    }
}

/// 流れ `this` の位置から終わりまでを読み、位置を進める。
///
/// # Errors
///
/// メモリの上の流れでないか、中身を読めなければ扱わない。
pub fn rest(mut view: Streams<'_>, this: ComObject) -> Result<Vec<u8>, Halt> {
    take_bytes(&mut view, this.0, u32::MAX)
}
