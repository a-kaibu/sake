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
    pub(super) const VISIBLE: State = State(30);
    pub(super) const INDETERMINATE: State = State(32);
    pub(super) const DEFAULT: State = State(39);
}

impl States {
    pub(super) const fn has(self, state: State) -> bool {
        matches!(self.0.checked_shr(state.0), Some(rest) if rest & 1 != 0)
    }
}

/// 画面に出ている部品の見分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Presence {
    /// `SHOWING` の状態を持つ部品が出ている。
    Showing,
    /// GTK 4.12 より前の GTK 4 は `SHOWING` をウィンドウにしか付けない。隠れた部品は子の一覧に入らず、一覧の部品は
    /// `VISIBLE` を持つ (`gtkatspicontext.c` の `collect_states` と `gtk_accessible_should_present`)。
    Visible,
}

impl Presence {
    /// アプリの `ToolkitName` と `Version` から決める。
    pub(super) fn of(toolkit: &str, version: &str) -> Presence {
        let mut numbers = version.split('.').map(str::parse::<u32>);
        match (toolkit, numbers.next(), numbers.next()) {
            ("GTK", Some(Ok(4)), Some(Ok(minor))) if minor < 12 => Presence::Visible,
            _ => Presence::Showing,
        }
    }

    pub(super) const fn shows(self, states: States) -> bool {
        match self {
            Presence::Showing => states.has(State::SHOWING),
            Presence::Visible => states.has(State::VISIBLE),
        }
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
    /// アプリの根の部品の `ToolkitName` と `Version`。
    pub(super) toolkit: String,
    pub(super) version: String,
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Presence;

    proptest! {
        #[test]
        fn only_old_gtk_four_is_read_by_visibility(major in 0_u32..8, minor in 0_u32..40, micro in 0_u32..40, toolkit in "GTK|gtk|Qt|") {
            let version = format!("{major}.{minor}.{micro}");
            let old = toolkit == "GTK" && major == 4 && minor <= 11;
            prop_assert_eq!(Presence::of(&toolkit, &version) == Presence::Visible, old);
        }
    }
}
