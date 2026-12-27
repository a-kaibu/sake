//! 窓に付くシート (`NSAlert`)。動きは macOS 26 の記録 (`guest/mac/golden/appkit-alert.stdout`)。
//!
//! シートの付いた窓の部品は、画面を操作する呼ぶ側からは触れない (アクセシビリティの押下が `NO`)。プログラムが呼ぶ
//! `performClick:` は届く。

use super::{Child, Kind, Screen};

/// 窓に付いたシート。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// 画面の木の番号。
    pub serial: u32,
    /// 中身の部品。下に、文とボタンが画面の木の順に並ぶ。
    pub content: u64,
    /// 答えを渡すブロックの番地 (nil は 0)。
    pub handler: u64,
    /// ボタンの部品と、押したときの答え。
    pub answers: Vec<Answer>,
}

/// シートのボタンと、その答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// ボタンの部品。
    pub button: u64,
    /// 押したときの `NSModalResponse`。
    pub code: u64,
}

/// ボタンを足していないシートに付くボタンの題。答えは 0。
pub const DEFAULT_TITLE: &str = "OK";
/// 足した初めのボタンの答え (`NSAlertFirstButtonReturn`)。
const FIRST: u64 = 1000;

/// シートにする前の `NSAlert`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alert {
    /// `messageText`。
    pub message: Vec<u16>,
    /// `informativeText`。
    pub informative: Vec<u16>,
    /// `alertStyle`。
    pub style: u64,
    /// `addButtonWithTitle:` で足したボタンの部品。足した順。
    pub buttons: Vec<u64>,
    /// もう窓に付けたか。
    pub shown: bool,
}

impl Alert {
    /// 足したボタンの答え。足した順に 1000 から。
    ///
    /// # 契約
    /// - 後: macOS の記録と同じ答え @test(sake-mac-core appkit::views::sheets::tests::a_sheet_blocks_the_window_under_it)
    #[must_use]
    pub fn answers(&self) -> Vec<Answer> {
        self.buttons.iter().zip(FIRST..).map(|(&button, code)| Answer { button, code }).collect()
    }
}

/// 窓に付けるシート。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attaching {
    /// 付ける窓。
    pub window: u64,
    /// 中身の部品にする番地。
    pub content: u64,
    /// 文の欄にする番地と中身。上から順。
    pub texts: Vec<(u64, Vec<u16>)>,
    /// ボタンの部品と答え。足した順。
    pub answers: Vec<Answer>,
    /// 答えを渡すブロックの番地。
    pub handler: u64,
}

impl Screen {
    /// `attaching.window` にシートを付ける。ボタンの部品は先に置いておく。窓でないか、もうシートがあるか、ボタンの部品が
    /// 無ければ `false`。
    ///
    /// 画面の木では、文の後にボタンが足した順の逆に並ぶ。
    ///
    /// # 契約
    /// - 後: 窓の部品は呼ぶ側から触れない @test(sake-mac-core appkit::views::sheets::tests::a_sheet_blocks_the_window_under_it)
    pub fn attach(&mut self, attaching: Attaching) -> bool {
        let Attaching { window, content, texts, answers, handler } = attaching;
        if !self.windows.contains_key(&window) || self.sheets.contains_key(&window) || answers.iter().any(|answer| !self.views.contains_key(&answer.button)) {
            return false;
        }
        self.place(content, Kind::View);
        for (at, value) in texts {
            self.place(at, Kind::label(value));
            self.add(Child { parent: content, child: at });
        }
        for answer in answers.iter().rev() {
            self.add(Child { parent: content, child: answer.button });
        }
        let serial = self.number();
        self.sheets.insert(window, Sheet { serial, content, handler, answers });
        true
    }

    /// `window` のシートを外し、その部品を捨てて返す。
    ///
    /// # 契約
    /// - 後: 窓の部品にまた触れる @test(sake-mac-core appkit::views::sheets::tests::a_sheet_blocks_the_window_under_it)
    pub fn dismiss(&mut self, window: u64) -> Option<(Sheet, Vec<u64>)> {
        let sheet = self.sheets.remove(&window)?;
        let mut removed = vec![sheet.content];
        if let Some(view) = self.views.get(&sheet.content) {
            removed.extend(view.subviews.iter().copied());
        }
        for at in &removed {
            self.views.remove(at);
        }
        Some((sheet, removed))
    }

    /// 部品 `at` が、シートの付いた窓の中にあるか。
    #[must_use]
    pub(super) fn behind_sheet(&self, at: u64) -> bool {
        self.sheets.keys().any(|window| self.windows.get(window).is_some_and(|window| self.holds(window.content, at)))
    }

    /// ボタン `at` が付いたシートのボタンなら、その窓と答え。
    #[must_use]
    pub fn answering(&self, at: u64) -> Option<(u64, u64)> {
        self.sheets.iter().find_map(|(window, sheet)| sheet.answers.iter().find(|answer| answer.button == at).map(|answer| (*window, answer.code)))
    }
}

#[cfg(test)]
mod tests;
