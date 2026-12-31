//! 出来事を選ぶ旗。

/// 出来事を選ぶ旗の集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct EventMask(pub(in crate::server) u32);

impl EventMask {
    /// どちらかにある旗。
    pub(in crate::server) const fn or(self, other: EventMask) -> EventMask {
        EventMask(self.0 | other.0)
    }

    /// 両方にある旗。
    pub(in crate::server) const fn and(self, other: EventMask) -> EventMask {
        EventMask(self.0 & other.0)
    }

    /// `other` の旗を除いたもの。
    pub(in crate::server) const fn without(self, other: EventMask) -> EventMask {
        EventMask(self.0 & !other.0)
    }

    /// 同じ旗があるか。
    pub(in crate::server) const fn intersects(self, other: EventMask) -> bool {
        self.0 & other.0 != 0
    }

    /// 全ての旗が `other` にあるか。
    pub(in crate::server) const fn within(self, other: EventMask) -> bool {
        self.0 & !other.0 == 0
    }

    /// 旗が一つも無いか。
    pub(in crate::server) const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 旗の一つと、その組。
pub(in crate::server) mod mask {
    use super::EventMask;

    pub(in crate::server) const KEY_PRESS: EventMask = EventMask(1);
    pub(in crate::server) const KEY_RELEASE: EventMask = EventMask(1 << 1);
    pub(in crate::server) const BUTTON_PRESS: EventMask = EventMask(1 << 2);
    pub(in crate::server) const BUTTON_RELEASE: EventMask = EventMask(1 << 3);
    pub(in crate::server) const ENTER: EventMask = EventMask(1 << 4);
    pub(in crate::server) const LEAVE: EventMask = EventMask(1 << 5);
    /// ボタンを押していないときの動き (PointerMotion)。
    pub(in crate::server) const MOTION: EventMask = EventMask(1 << 6);
    pub(in crate::server) const MOTION_HINT: EventMask = EventMask(1 << 7);
    /// ボタンを押したままの動き (Button1Motion から Button5Motion と ButtonMotion)。
    pub(in crate::server) const DRAG: EventMask = EventMask(0x3F00);
    pub(in crate::server) const KEYMAP: EventMask = EventMask(1 << 14);
    pub(in crate::server) const EXPOSURE: EventMask = EventMask(1 << 15);
    pub(in crate::server) const COLORMAP_CHANGE: EventMask = EventMask(1 << 23);
    pub(in crate::server) const VISIBILITY: EventMask = EventMask(1 << 16);
    pub(in crate::server) const STRUCTURE: EventMask = EventMask(1 << 17);
    pub(in crate::server) const RESIZE_REDIRECT: EventMask = EventMask(1 << 18);
    pub(in crate::server) const SUBSTRUCTURE: EventMask = EventMask(1 << 19);
    pub(in crate::server) const SUBSTRUCTURE_REDIRECT: EventMask = EventMask(1 << 20);
    pub(in crate::server) const FOCUS: EventMask = EventMask(1 << 21);
    pub(in crate::server) const PROPERTY: EventMask = EventMask(1 << 22);
    /// 一つの接続だけが選べる出来事。
    pub(in crate::server) const EXCLUSIVE: EventMask = BUTTON_PRESS.or(RESIZE_REDIRECT).or(SUBSTRUCTURE_REDIRECT);
    /// 子で止めて親に送らないようにできる出来事 (キー、ボタン、ポインタの動き)。
    pub(in crate::server) const PROPAGATABLE: EventMask = EventMask(0x3F4F);
    /// 定義のある旗の全部。
    pub(in crate::server) const ALL: EventMask = EventMask(0x01FF_FFFF);
}
