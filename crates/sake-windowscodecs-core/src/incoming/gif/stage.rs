//! 塊をたどる途中の、次に要るものと直前の呼び出し。

use sake_save::Save;

use super::loading::Part;

/// 塊の中で、窓に要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Want {
    /// 塊の区切り。
    Introducer,
    /// 拡張の種類。
    Label,
    /// 小塊の長さ。
    Length {
        /// 長さの位置。
        at: u64,
        /// 拡張の種類。
        label: u8,
    },
    /// アプリの拡張の一つ目の小塊の中身。
    Name {
        /// 長さの位置。
        at: u64,
    },
    /// 図形の制御の終わりの 0。
    Terminator,
    /// 絵の記述子。
    Descriptor,
    /// 絵の LZW の符号の大きさ。
    CodeSize,
}

/// 位置を聞いて塊へ移って戻る間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Inside {
    /// 何もしない。次は `next` の塊。
    Skip {
        /// 次の塊の位置。
        next: u64,
    },
    /// 文字の拡張の中身を流れから読む。次は `next` の塊。
    Text {
        /// 次の塊の位置。
        next: u64,
    },
    /// 図形の制御の中身を読む。
    Control,
    /// 絵の記述子を読む。
    Image,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 先頭へ移った。
    Start,
    /// 位置を聞いた。
    Before,
    /// 初めの窓を読んだ。
    Head,
    /// 窓の後で位置を聞いた。
    After,
    /// 先頭へ戻した。
    Zero,
    /// 大きさを聞いた。
    Sized,
    /// 窓の終わりへ移った。
    End,
    /// 画面の見出しを読む前に位置を聞いた。
    Keep,
    /// 見出しのために先頭へ移った。
    Top,
    /// 画面の見出しを読んだ。
    Screen,
    /// 元の位置へ戻した。`failed` があれば断る。
    Restore {
        /// 見出しの読みの失敗。
        failed: Option<u32>,
    },
    /// 窓を読み直す位置へ移った。
    Seek(Want),
    /// 窓を読み直した。
    Fill(Want),
    /// 窓の残りに読み足した。
    Gather(Want),
    /// 塊の始まりへ行く前に位置を聞いた。
    Here(Inside),
    /// 塊の始まりへ移った。
    Visit(Inside),
    /// 文字の拡張の前に位置を聞いた。
    TextPlace(Inside),
    /// 文字の拡張を読んだ。
    TextRead(Inside),
    /// 文字の拡張の始まりへ戻した。
    TextBack(Inside),
    /// 元の位置へ戻した。
    Return(Inside),
    /// 図形の制御の前に位置を聞いた。
    ControlPlace,
    /// 図形の制御の中身へ移った。
    ControlSeek,
    /// 図形の制御の中身を読んだ。
    ControlRead,
    /// 図形の制御の前の位置へ戻した。
    ControlBack,
    /// OnLoad で画面の見出しを読んだ後、窓の終わりへ移った。`failed` があれば断る。
    Resume {
        /// 見出しの読みの失敗。
        failed: Option<u32>,
    },
    /// OnLoad で塊の中身の読みをしている。
    Item(Part, Inside),
}
