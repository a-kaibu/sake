//! 今ある利用者の名前空間に入る (`setns`)。

use super::{Member, Users};
use crate::userns::places::Place;

impl Users {
    /// `process` を名前空間 `place` に入れる (`setns`)。入ってよいかは呼ぶ側が確かめる。
    ///
    /// # 契約
    /// - 後: 入った名前空間の権限を全て持つ @test(sake-linux-core userns::tests::a_joined_space_is_capable)
    pub fn join(&mut self, process: u32, place: Place) {
        match place.space() {
            Some(space) => {
                self.members.insert(process, Member { space, capable: true });
            }
            None => {
                self.members.remove(&process);
            }
        }
    }
}
