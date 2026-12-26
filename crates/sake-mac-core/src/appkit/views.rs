//! 窓と部品の状態。番地はゲストのオブジェクトの番地で、文字は UTF-16。
//!
//! 作ったばかりの値は macOS 26 の記録 (`guest/mac/golden/appkit.stdout`)。

use sake_ordered::BTreeMap;

/// 部品の種類と、種類ごとの持ち物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 素の `NSView`。
    View,
    /// `initWithFrame:` で作った `NSTextField` (打てて、選べて、縁がある)。
    Field {
        /// 中の文字。
        value: Vec<u16>,
    },
    /// `labelWithString:` で作った `NSTextField`。
    Label {
        /// 中の文字。
        value: Vec<u16>,
    },
    /// 押しボタン。
    Button {
        /// 上の文字。
        title: Vec<u16>,
        /// 押したときに送る相手。
        target: Target,
        /// 押したときに送るセレクタの番地。
        action: Action,
    },
}

/// 押したときに送る相手の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target(pub u64);

/// 押したときに送るセレクタの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action(pub u64);

/// 部品。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// 種類。
    pub kind: Kind,
    /// 下の部品 (後に足したものが後ろ)。
    pub subviews: Vec<u64>,
    /// 上の部品。
    pub parent: Option<u64>,
}

/// 窓。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// 中身の部品。
    pub content: u64,
    /// 題。
    pub title: Vec<u16>,
    /// 画面に出ているか。
    pub visible: bool,
}

/// 親と子の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// 上の部品。
    pub parent: u64,
    /// 下の部品。
    pub child: u64,
}

/// 開く窓と、その中身の部品の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 窓。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
}

/// 窓と部品の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// 番地から部品。
    pub views: BTreeMap<u64, View>,
    /// 番地から窓。
    pub windows: BTreeMap<u64, Window>,
}

impl Screen {
    /// `at` に、どこにも入っていない部品を置く。
    ///
    /// # 契約
    /// - 後: 下の部品の無い部品 @test(sake-mac-core appkit::views::tests::a_view_moves_to_its_new_parent)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの番地でも
    pub fn place(&mut self, at: u64, kind: Kind) {
        self.views.insert(at, View { kind, subviews: Vec::new(), parent: None });
    }

    /// 中身の部品を持つ、題の無い出ていない窓を置く。
    ///
    /// # 契約
    /// - 後: 題は空で、出ていない @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの番地でも
    pub fn open(&mut self, opening: Opening) {
        let Opening { window, content } = opening;
        self.place(content, Kind::View);
        self.windows.insert(window, Window { content, title: Vec::new(), visible: false });
    }

    /// `ancestor` が `view` 自身かその上か。
    fn holds(&self, ancestor: u64, view: u64) -> bool {
        let mut at = Some(view);
        // (上をたどる回数は部品の数まで)
        for _ in 0..=self.views.len() {
            match at {
                Some(found) if found == ancestor => return true,
                Some(found) => at = self.views.get(&found).and_then(|view| view.parent),
                None => return false,
            }
        }
        false
    }

    /// `pair.child` を `pair.parent` の下の一番後ろに移す。部品でないものと、自分の下に自分を入れる形は `false`。
    ///
    /// # 契約
    /// - 後: 前の親からは外れ、新しい親の一番後ろにある @test(sake-mac-core appkit::views::tests::a_view_moves_to_its_new_parent)
    /// - 変える: self
    pub fn add(&mut self, pair: Child) -> bool {
        let Child { parent, child } = pair;
        if !self.views.contains_key(&parent) || !self.views.contains_key(&child) || self.holds(child, parent) {
            return false;
        }
        let before = self.views.get(&child).and_then(|view| view.parent);
        if let Some(old) = before.and_then(|before| self.views.get_mut(&before)) {
            old.subviews.retain(|at| *at != child);
        }
        if let Some(view) = self.views.get_mut(&child) {
            view.parent = Some(parent);
        }
        if let Some(view) = self.views.get_mut(&parent) {
            view.subviews.push(child);
        }
        true
    }

    /// 窓 `at` を閉じる。出ている最後の窓を閉じたなら `true`。
    ///
    /// # 契約
    /// - 後: 出ていない。出ている窓を閉じて、他に出ている窓が無ければ `true` @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの番地でも (窓でなければ false)
    pub fn close(&mut self, at: u64) -> bool {
        let Some(window) = self.windows.get_mut(&at) else { return false };
        let shown = window.visible;
        window.visible = false;
        shown && !self.windows.values().any(|window| window.visible)
    }
}

#[cfg(test)]
mod tests;
