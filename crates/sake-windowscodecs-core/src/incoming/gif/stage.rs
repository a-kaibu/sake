//! 塊をたどる途中の、次に要るものと直前の呼び出し。

use sake_save::Save;

use super::loading::Part;

/// 塊の中で、窓に要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Want {
    /// 塊の区切り。
    #[save(1)]
    Introducer,
    /// 拡張の種類。
    #[save(2)]
    Label,
    /// 小塊の長さ。
    #[save(3)]
    Length {
        /// 長さの位置。
        #[save(1)]
        at: u64,
        /// 拡張の種類。
        #[save(2)]
        label: u8,
    },
    /// アプリの拡張の一つ目の小塊の中身。
    #[save(4)]
    Name {
        /// 長さの位置。
        #[save(1)]
        at: u64,
    },
    /// 図形の制御の終わりの 0。
    #[save(5)]
    Terminator,
    /// 絵の記述子。
    #[save(6)]
    Descriptor,
    /// 絵の LZW の符号の大きさ。
    #[save(7)]
    CodeSize,
}

/// 位置を聞いて塊へ移って戻る間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Inside {
    /// 何もしない。次は `next` の塊。
    #[save(1)]
    Skip {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 文字の拡張の中身を流れから読む。次は `next` の塊。
    #[save(2)]
    Text {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 図形の制御の中身を読む。
    #[save(3)]
    Control,
    /// 絵の記述子を読む。
    #[save(4)]
    Image,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 先頭へ移った。
    #[save(1)]
    Start,
    /// 位置を聞いた。
    #[save(2)]
    Before,
    /// 初めの窓を読んだ。
    #[save(3)]
    Head,
    /// 窓の後で位置を聞いた。
    #[save(4)]
    After,
    /// 先頭へ戻した。
    #[save(5)]
    Zero,
    /// 大きさを聞いた。
    #[save(6)]
    Sized,
    /// 窓の終わりへ移った。
    #[save(7)]
    End,
    /// 画面の見出しを読む前に位置を聞いた。
    #[save(8)]
    Keep,
    /// 見出しのために先頭へ移った。
    #[save(9)]
    Top,
    /// 画面の見出しを読んだ。
    #[save(10)]
    Screen,
    /// 元の位置へ戻した。`failed` があれば断る。
    #[save(11)]
    Restore {
        /// 見出しの読みの失敗。
        #[save(1)]
        failed: Option<u32>,
    },
    /// 窓を読み直す位置へ移った。
    #[save(12)]
    Seek(#[save(1)] Want),
    /// 窓を読み直した。
    #[save(13)]
    Fill(#[save(1)] Want),
    /// 窓の残りに読み足した。
    #[save(14)]
    Gather(#[save(1)] Want),
    /// 塊の始まりへ行く前に位置を聞いた。
    #[save(15)]
    Here(#[save(1)] Inside),
    /// 塊の始まりへ移った。
    #[save(16)]
    Visit(#[save(1)] Inside),
    /// 文字の拡張の前に位置を聞いた。
    #[save(17)]
    TextPlace(#[save(1)] Inside),
    /// 文字の拡張を読んだ。
    #[save(18)]
    TextRead(#[save(1)] Inside),
    /// 文字の拡張の始まりへ戻した。
    #[save(19)]
    TextBack(#[save(1)] Inside),
    /// 元の位置へ戻した。
    #[save(20)]
    Return(#[save(1)] Inside),
    /// 図形の制御の前に位置を聞いた。
    #[save(21)]
    ControlPlace,
    /// 図形の制御の中身へ移った。
    #[save(22)]
    ControlSeek,
    /// 図形の制御の中身を読んだ。
    #[save(23)]
    ControlRead,
    /// 図形の制御の前の位置へ戻した。
    #[save(24)]
    ControlBack,
    /// OnLoad で画面の見出しを読んだ後、窓の終わりへ移った。`failed` があれば断る。
    #[save(26)]
    Resume {
        /// 見出しの読みの失敗。
        #[save(1)]
        failed: Option<u32>,
    },
    /// OnLoad で塊の中身の読みをしている。
    #[save(25)]
    Item(#[save(1)] Part, #[save(2)] Inside),
}
