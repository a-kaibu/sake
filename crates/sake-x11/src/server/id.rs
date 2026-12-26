//! 資源の番号。ウィンドウ・字形・GC は一つの番号の空間を分け合うが、使える所が違うので型を分ける。

/// ウィンドウの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct WindowId(pub(super) u32);

impl WindowId {
    /// 返事と出来事の欄に書く番号。ウィンドウが無い欄は None (0)。
    pub(super) const fn or_none(window: Option<WindowId>) -> u32 {
        match window {
            Some(WindowId(number)) => number,
            None => 0,
        }
    }
}

/// 開いた字形の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FontId(pub(super) u32);

/// GC の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContextId(pub(super) u32);

/// pixmap の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PixmapId(pub(super) u32);
