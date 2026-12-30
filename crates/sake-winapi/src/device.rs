//! 他の DLL の処理が、GDI の物について尋ねること。gdi32 の状態を持つ型が実装する。

/// GDI の物の表に、物が DC かを尋ねる。
pub trait DeviceContexts {
    /// 物 `handle` は DC か。GDI に無い物なら `None`。
    fn is_dc(&self, handle: u32) -> Option<bool>;
}
