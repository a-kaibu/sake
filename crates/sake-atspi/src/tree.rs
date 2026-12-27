//! 読んだ部品の木の値。

/// 部品の持つ状態 (AT-SPI の `AtspiStateType` の番号のビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct States(pub(super) u64);

/// 読む状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State(u32);

impl State {
    pub(super) const CHECKED: State = State(4);
    pub(super) const EDITABLE: State = State(7);
    pub(super) const FOCUSED: State = State(12);
    pub(super) const SELECTED: State = State(23);
    pub(super) const SENSITIVE: State = State(24);
    pub(super) const SHOWING: State = State(25);
    pub(super) const INDETERMINATE: State = State(32);
    pub(super) const DEFAULT: State = State(39);
}

impl States {
    pub(super) const fn has(self, state: State) -> bool {
        matches!(self.0.checked_shr(state.0), Some(rest) if rest & 1 != 0)
    }
}

/// 部品の画面の上の範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Extents {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl Extents {
    /// 中央の点。範囲が空なら無い。
    pub(super) const fn centre(self) -> Option<sake_scene::Point> {
        if self.width <= 0 || self.height <= 0 {
            return None;
        }
        Some(sake_scene::Point { x: self.x.saturating_add(self.width / 2), y: self.y.saturating_add(self.height / 2) })
    }
}

/// 読んだ部品。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Node {
    /// AT-SPI の役割の番号。
    pub(super) role: u32,
    pub(super) name: String,
    pub(super) states: States,
    /// 文字を持つ部品の文字。
    pub(super) text: Option<String>,
    /// 押す動作 (`org.a11y.atspi.Action`) を持つ。
    pub(super) actions: bool,
    /// 中身を置き換えられる (`org.a11y.atspi.EditableText`)。
    pub(super) editable: bool,
    /// 書ける欄の範囲。
    pub(super) extents: Option<Extents>,
    /// 子の部品の番号。
    pub(super) children: Vec<sake_scene::Id>,
}
