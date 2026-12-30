//! 時系列の出来事: 画面の提示、入力、音、資源の推移、API の呼び出しの引数と戻り値、実行の停止。
//!
//! 計測点は [`crate::Meter::event`] に、仮想の時刻 (kome の時計、ナノ秒) とともに [`Event`] を渡す。
//! 記録器は実時間 (記録を始めてからのナノ秒) を添え、名前を引いた形 ([`Mark`]) で覚える。
//! 体感の指標 ([`crate::experience`]) はこの列から計算する。

use sake_num::{OrAbsent as _, Absent};

use crate::Frame;
mod gauge;
pub use gauge::{Gauge, GAUGES, Gauges};

/// 入力の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputKind {
    /// ポインタが動いた。
    Move,
    /// ボタンを押した。
    ButtonDown,
    /// ボタンを離した。
    ButtonUp,
    /// ホイールを回した。
    Wheel,
    /// キーを押した。
    KeyDown,
    /// キーを離した。
    KeyUp,
    /// ホストのウィンドウのフォーカスが変わった。
    Focus,
    /// IME の入力。
    Ime,
    /// 利用者が最小化したウィンドウを元に戻すよう求めた。
    Restore,
}

impl InputKind {
    /// 全ての種類。
    pub const ALL: [InputKind; 9] = [InputKind::Move, InputKind::ButtonDown, InputKind::ButtonUp, InputKind::Wheel, InputKind::KeyDown, InputKind::KeyUp, InputKind::Focus, InputKind::Ime, InputKind::Restore];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う、空白を含まない名前 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            InputKind::Move => "move",
            InputKind::ButtonDown => "down",
            InputKind::ButtonUp => "up",
            InputKind::Wheel => "wheel",
            InputKind::KeyDown => "keydown",
            InputKind::KeyUp => "keyup",
            InputKind::Focus => "focus",
            InputKind::Ime => "ime",
            InputKind::Restore => "restore",
        }
    }

    /// 押す入力 (応答を待つ入力) か。ポインタの移動・離す入力・フォーカス・IME は、画面の変化を求めない。
    ///
    /// # 契約
    /// - 後: ボタンを押す・ホイール・キーを押すなら真 @test(input_latency_is_measured_to_the_next_frame)
    #[must_use]
    pub const fn answered(self) -> bool {
        match self {
            InputKind::ButtonDown | InputKind::Wheel | InputKind::KeyDown | InputKind::Restore => true,
            InputKind::Move | InputKind::ButtonUp | InputKind::KeyUp | InputKind::Focus | InputKind::Ime => false,
        }
    }
}

/// API の呼び出しの戻り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returned {
    /// 呼び出しからすぐ戻った: EAX と、その時の最後のエラー。
    Value {
        /// EAX。
        eax: u32,
        /// スレッドの最後のエラーコード (スレッド環境を読めなければ `None`)。
        last_error: Option<u32>,
    },
    /// すぐには戻らなかった (待ち、手続きの呼び出し、例外、スレッドの終わり)。
    Later,
}

/// 計測点が伝える出来事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// 画面を見せた。
    Frame {
        /// ウィンドウのハンドル。
        window: u32,
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 入力を互換層へ渡した。
    Input(InputKind),
    /// 音の流れを開いた。
    SoundOpen {
        /// 流れ。
        stream: u32,
        /// サンプリング周波数。
        rate: u32,
        /// 一秒のバイト数。
        bytes_per_second: u32,
    },
    /// 音を鳴らした (時刻は鳴らし終えた仮想の時刻)。
    Sound {
        /// 流れ。
        stream: u32,
        /// PCM のバイト数。
        bytes: u32,
    },
    /// 音の出力装置が鳴らすものを失って止まった。
    SoundStarved {
        /// 流れ。
        stream: u32,
    },
    /// 資源の量。
    Gauges(Gauges),
    /// API の呼び出し ([`crate::Meter::wants_args`] が真のときだけ)。
    Call {
        /// モジュール。
        module: &'static str,
        /// 名前。
        name: &'static str,
        /// 呼び出し元の戻り先。
        caller: u32,
        /// スタックから読んだ引数。
        args: Vec<u32>,
        /// 戻り方。
        returned: Returned,
    },
    /// 実行が止まった (終わり方と、止まったスレッドの呼び出しの連なり、内側から)。
    Stop {
        /// 止まった命令か入口のアドレス。
        eip: u32,
        /// 終わり方。
        reason: String,
        /// 呼び出しの連なり (外側から)。
        stack: Vec<Frame>,
    },
}

/// 記録した出来事 (名前を引いた形)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// 画面を見せた。
    Frame {
        /// ウィンドウのハンドル。
        window: u32,
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 入力を互換層へ渡した。
    Input(InputKind),
    /// 音の流れを開いた。
    SoundOpen {
        /// 流れ。
        stream: u32,
        /// サンプリング周波数。
        rate: u32,
        /// 一秒のバイト数。
        bytes_per_second: u32,
    },
    /// 音を鳴らした。
    Sound {
        /// 流れ。
        stream: u32,
        /// PCM のバイト数。
        bytes: u32,
    },
    /// 音の出力装置が止まった。
    SoundStarved {
        /// 流れ。
        stream: u32,
    },
    /// 資源の量。
    Gauges(Gauges),
    /// API の呼び出し。
    Call {
        /// `モジュール!名前`。
        api: String,
        /// 呼び出し元 (名前を引いた位置)。
        caller: String,
        /// 引数。
        args: Vec<u32>,
        /// 戻り方。
        returned: Returned,
    },
    /// 実行が止まった。
    Stop {
        /// 止まった命令か入口のアドレス。
        eip: u32,
        /// 終わり方。
        reason: String,
        /// 呼び出しの連なりの枠の名前 (外側から)。
        stack: Vec<String>,
    },
}

/// 時刻を添えた出来事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    /// 記録を始めてからの実時間 (ナノ秒)。
    pub wall_ns: u64,
    /// 仮想の時刻 (kome の時計、ナノ秒)。
    pub at_ns: u64,
    /// 出来事。
    pub mark: Mark,
}

/// 見つかった、実装していない import。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Missing {
    /// モジュール (DLL の名前)。
    pub module: String,
    /// 関数の名前、または序数。
    pub symbol: String,
    /// 呼ばれて実行を止めたか。
    pub called: bool,
}
