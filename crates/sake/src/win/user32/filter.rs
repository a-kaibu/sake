//! 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の引数)。

use crate::win::user32::Hwnd;

/// 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の hwnd・first・last)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// 宛先。
    pub target: Target,
    /// 番号の範囲。上限 0 は上限なし、逆順は両端を含む区間の外側。`None` なら全て。
    pub range: Option<(u32, u32)>,
}

/// 取り出すメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 全て (hwnd が NULL)。
    Any,
    /// スレッドへのメッセージだけ (hwnd が -1)。
    Thread,
    /// このウィンドウへのメッセージだけ。
    Window(Hwnd),
}

impl Filter {
    /// `first`・`last` から作る。両方 0 なら全ての番号。
    ///
    /// # 契約
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Target, u32, u32) -> Filter)]
    pub const fn new(target: Target, first: u32, last: u32) -> Filter {
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    pub const fn accepts(&self, hwnd: u32, message: u32) -> bool {
        let target = match self.target {
            Target::Any => true,
            Target::Thread => hwnd == 0,
            Target::Window(window) => window.0 == hwnd,
        };
        let range = match self.range {
            None => true,
            Some((first, 0)) => first <= message,
            Some((first, last)) if first > last => message < last || first < message,
            Some((first, last)) => first <= message && message <= last,
        };
        target && range
    }
}
