//! 入力の機器の出来事。ホストは届いた順に渡し、互換層が Windows と同じ規則でメッセージと
//! キーの状態にする。ホストの座標とキーはここで Windows の形 (画面の座標、仮想キー、走査コード)
//! に揃える。出来事は記録と再生の対象である (同じ出来事の列からは同じ実行になる)。

use kome::Instant;

/// 仮想キーの番号 (VK_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Vk(pub u8);

/// 走査コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    /// 下の 8 ビット。
    pub code: u8,
    /// 拡張キー (0xE0 の前置き) か。
    pub extended: bool,
}

/// マウスのボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    /// 左。
    Left,
    /// 右。
    Right,
    /// 中。
    Middle,
}

/// IME の出来事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ime {
    /// 変換を始めた。
    Start,
    /// 変換中の文字列が変わった。
    Compose {
        /// 変換中の文字列。
        text: String,
    },
    /// 文字列を確定した。
    Commit {
        /// 確定した文字列。
        text: String,
    },
    /// 変換を終えた。
    End,
}

/// 入力の機器の出来事一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    /// ポインタが画面の座標 (`x`, `y`) へ動いた。
    Move {
        /// 横。
        x: i32,
        /// 縦。
        y: i32,
    },
    /// ボタンを押した・離した。位置はその時のポインタの位置。
    Button {
        /// ボタン。
        button: Button,
        /// 押したか。
        down: bool,
    },
    /// ホイールを回した (120 が一段、正が奥)。
    Wheel {
        /// 量。
        delta: i16,
    },
    /// キーを押した・離した。
    Key {
        /// 仮想キー。
        vk: Vk,
        /// 走査コード。
        scan: Scan,
        /// 押したか。
        down: bool,
    },
    /// 文字を一つ送った (仮想キー VK_PACKET、UTF-16 の単位)。
    Text {
        /// UTF-16 の単位。
        unit: u16,
        /// 押したか。
        down: bool,
    },
    /// ホストのウィンドウがフォーカスを得た・失った (他のアプリへ移った)。
    Focus {
        /// 得たか。
        focused: bool,
    },
    /// IME。
    Ime(Ime),
}

/// 入力の機器。
pub trait Input {
    /// 時刻 `now` までに届いた出来事を、届いた順に一つ。
    fn input(&mut self, now: Instant) -> Option<InputEvent>;
    /// 次の出来事が届く時刻が分かっていれば、その時刻。
    fn next_input(&mut self) -> Option<Instant>;
}
