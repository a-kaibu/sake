//! 窓: 開く、出す、前に並べる、閉じる。

use super::{Kind, Screen, Style};

/// 窓。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// 作った順の番号 (画面の木のハンドル)。
    pub serial: u32,
    /// 前に出した順 (大きいほど前)。
    pub raised: u32,
    /// 中身の部品。
    pub content: u64,
    /// 題。
    pub title: Vec<u16>,
    /// 画面に出ているか。
    pub visible: bool,
    /// 閉じるボタンがある (`styleMask` の `NSWindowStyleMaskClosable`)。
    pub closable: bool,
    /// キーウィンドウになれる (`canBecomeKeyWindow`): 題の帯か大きさを変える縁がある。
    pub keyable: bool,
    /// `level`。大きい窓ほど前。
    pub level: i64,
    /// 画面に出したので、AppKit が持っている。閉じると手放す。
    pub held: bool,
}

/// 開く窓と、その中身の部品の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 窓。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
    /// `styleMask`。
    pub style: u64,
}

/// 中身を入れ替える窓と、中身にする部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    /// 窓。
    pub window: u64,
    /// 中身にする部品。
    pub view: u64,
}

/// `NSWindowStyleMaskClosable`。
const CLOSABLE: u64 = 2;

/// `NSWindowStyleMaskTitled` と `NSWindowStyleMaskResizable`。
const KEYABLE: u64 = 1 | 8;

impl Window {
    /// 重なりの順。大きいほど前で、高さ (`level`) が前に出した順より先。
    #[must_use]
    pub const fn depth(&self) -> (i64, u32) {
        (self.level, self.raised)
    }
}

impl Screen {
    /// 中身の部品を持つ、題の無い出ていない窓を置く。
    ///
    /// # 契約
    /// - 後: 題は空で、出ていない @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    pub fn open(&mut self, opening: Opening) {
        let Opening { window, content, style } = opening;
        self.place(content, Kind::View);
        let serial = self.number();
        self.windows.insert(window, Window { serial, raised: 0, content, title: Vec::new(), visible: false, closable: style & CLOSABLE != 0, keyable: style & KEYABLE != 0, level: 0, held: false });
    }

    /// 窓 `at` を出して前に置く。入力先は変えない (`setIsVisible:`)。
    ///
    /// # 契約
    /// - 後: 出ていて一番前 @test(sake-mac-core appkit::views::tests::showing_a_window_does_not_take_the_keys)
    pub fn show(&mut self, at: u64) {
        let raised = self.number();
        if let Some(window) = self.windows.get_mut(&at) {
            (window.visible, window.raised) = (true, raised);
        }
    }

    /// 窓 `window` の中身の部品を `view` にして、前の中身を返す。`view` がどこにも入っていない部品でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 部品でないもの、上の部品のある部品、ほかの窓の中身は `None`
    /// - 後: 中身は `view` で、前の中身の中にあった入力先は無い @test(sake-mac-core appkit::views::tests::covering::a_content_view_replaces_the_old_one)
    pub fn set_content(&mut self, content: Content) -> Option<u64> {
        let Content { window, view } = content;
        let loose = self.views.get(&view).is_some_and(|found| found.parent.is_none());
        let taken = self.windows.iter().any(|(&other, held)| other != window && held.content == view);
        if !loose || taken {
            return None;
        }
        let old = self.windows.get(&window)?.content;
        if old != view && self.focus.is_some_and(|focus| self.holds(old, focus)) {
            self.focus = None;
        }
        self.windows.get_mut(&window)?.content = view;
        Some(old)
    }

    /// 窓 `at` を前に出す。入力先が無く、窓の中の欄が一つなら、それが入力先になる (欄が複数の窓の順は測っていない)。
    ///
    /// # 契約
    /// - 後: 出ていて一番前。欄が一つの窓は、それが入力先 @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
    /// - 後: キーウィンドウになれない窓は入力先を作らない @test(sake-mac-core appkit::views::tests::covering::a_borderless_window_does_not_take_the_keys)
    pub fn order_front(&mut self, at: u64) {
        self.show(at);
        let Some(content) = self.windows.get(&at).filter(|window| window.keyable).map(|window| window.content) else { return };
        if self.focus.is_none() {
            let fields: Vec<u64> = self.views.keys().copied().filter(|view| matches!(self.views.get(view).map(|view| &view.kind), Some(Kind::Field { style: Style { editable: true, .. }, .. })) && self.holds(content, *view)).collect();
            if let &[field] = fields.as_slice() {
                self.focus_field(field);
            }
        }
    }

    /// 窓 `at` を閉じる。出ている最後の窓を閉じたなら `true`。
    ///
    /// # 契約
    /// - 後: 出ていない。出ている窓を閉じて、他に出ている窓が無ければ `true` @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    pub fn close(&mut self, at: u64) -> bool {
        let Some(window) = self.windows.get_mut(&at) else { return false };
        let (shown, content) = (window.visible, window.content);
        window.visible = false;
        if self.focus.is_some_and(|focus| self.holds(content, focus)) {
            self.focus = None;
        }
        // (パネルは「最後の窓」に数えない)
        shown && !self.is_panel(at) && !self.windows.iter().any(|(found, window)| window.visible && !self.is_panel(*found))
    }
}
