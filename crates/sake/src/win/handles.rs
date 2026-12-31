//! ゲストに見せるハンドルの表 (中身は [`sake_kernel32_core::handles`])。

use kome::ObjectId;

pub use sake_kernel32_core::handles::{Handle, Handles, MutexRef, NetOwner, Object, SharedRef, Signal, SocketKey, ThreadRef, key};

impl super::Core {
    /// ハンドル `handle` のイベントの、kome のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: イベントのハンドルでなければ `None`
    /// - 後: イベントを立てる kome のオブジェクト @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
    #[must_use]
    pub fn event(&self, handle: u32) -> Option<ObjectId> {
        match self.handles.get(Handle(handle)) {
            Some(Object::Event(event)) => Some(event.object),
            _ => None,
        }
    }
}
