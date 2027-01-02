//! 絵の物と、その絵を作ったエンコーダー。

use sake_save::Save;
use sake_winapi::step::Halt;

use crate::answering::foreign;
use crate::object::Object;
use crate::refusal::Refusal;

use super::asking::State;
use super::{Encoding, Stage};

/// 絵の物の持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct FrameId {
    /// エンコーダー (番地)。
    pub encoder: u32,
    /// [`Encoding::adopt`] の返した番号。
    pub number: u32,
}

/// 呼ばれた絵から見たエンコーダー。
pub(super) struct Owned<'a> {
    /// エンコーダーの番地。
    pub encoder: u32,
    /// エンコーダーの状態。
    pub encoding: &'a mut Encoding,
    number: u32,
}

impl Owned<'_> {
    /// 後の絵を作られた絵か。その絵の呼び出しは、Commit した後と同じ。
    ///
    /// # 契約
    /// - 後: 絵の番号がエンコーダーの最後の番号でなければ真 @test(only_the_last_frame_is_open)
    pub const fn stale(&self) -> bool {
        self.number != self.encoding.frames
    }

    /// この絵の段階。
    ///
    /// # Errors
    ///
    /// 後の絵があれば WRONGSTATE、ほかは [`Encoding::stage`] の拒み。
    ///
    /// # 契約
    /// - 後: 後の絵が無ければエンコーダーの絵の段階 @test(only_the_last_frame_is_open)
    pub fn stage(&mut self) -> Result<&mut Stage, Refusal> {
        if self.stale() {
            return Err(Refusal::WrongState);
        }
        self.encoding.stage()
    }
}

impl State<'_> {
    /// `this` の絵と、そのエンコーダー。
    pub(super) fn owner(&mut self, this: u32) -> Result<Owned<'_>, Halt> {
        let Some(&Object::EncodeFrame(frame)) = self.objects.kind_ref(this) else { return Err(foreign()) };
        Ok(Owned { encoder: frame.encoder, encoding: self.encoding(frame.encoder)?, number: frame.number })
    }
}
