//! 時系列の出来事: 画面の提示、入力、音、資源の推移、API の呼び出しの引数と戻り値、実行の停止。
//!
//! 計測点は [`crate::Meter::event`] に、仮想の時刻 (kome の時計、ナノ秒) とともに [`Event`] を渡す。
//! 記録器は実時間 (記録を始めてからのナノ秒) を添え、名前を引いた形 ([`Mark`]) で覚える。
//! 体感の指標 ([`crate::experience`]) はこの列から計算する。

use crate::Frame;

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
}

impl InputKind {
    /// 全ての種類。
    pub const ALL: [InputKind; 8] = [InputKind::Move, InputKind::ButtonDown, InputKind::ButtonUp, InputKind::Wheel, InputKind::KeyDown, InputKind::KeyUp, InputKind::Focus, InputKind::Ime];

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
        }
    }

    /// 押す入力 (応答を待つ入力) か。ポインタの移動・離す入力・フォーカス・IME は、画面の変化を求めない。
    ///
    /// # 契約
    /// - 後: ボタンを押す・ホイール・キーを押すなら真 @test(input_latency_is_measured_to_the_next_frame)
    #[must_use]
    pub const fn answered(self) -> bool {
        match self {
            InputKind::ButtonDown | InputKind::Wheel | InputKind::KeyDown => true,
            InputKind::Move | InputKind::ButtonUp | InputKind::KeyUp | InputKind::Focus | InputKind::Ime => false,
        }
    }
}

/// 資源の量の種類 ([`Gauges`] の欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gauge {
    /// 開いているハンドルの数。
    Handles,
    /// kome のスレッドの数。
    Threads,
    /// kome のオブジェクトの数。
    Objects,
    /// kome の時計の数。
    Timers,
    /// 終わっていない I/O の数。
    Ios,
    /// ゲストのメモリの実体の数。
    Backings,
    /// ゲストのメモリの実体のバイト数。
    GuestBytes,
    /// 翻訳したブロックの数 (累計)。
    Translated,
    /// 捨てたブロックの数 (累計)。
    Invalidated,
    /// 翻訳したコードが実行した命令 (累計)。
    Compiled,
    /// 参照実行器が実行した命令 (累計)。
    Interpreted,
    /// 音の出力装置が鳴らすものを失って止まった回数 (累計)。
    SoundStarved,
}

/// 資源の量の種類の数。
pub const GAUGES: usize = 12;

impl Gauge {
    /// 全ての種類 (記録の欄の並び)。
    pub const ALL: [Gauge; GAUGES] = [
        Gauge::Handles,
        Gauge::Threads,
        Gauge::Objects,
        Gauge::Timers,
        Gauge::Ios,
        Gauge::Backings,
        Gauge::GuestBytes,
        Gauge::Translated,
        Gauge::Invalidated,
        Gauge::Compiled,
        Gauge::Interpreted,
        Gauge::SoundStarved,
    ];

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う、空白と `=` を含まない名前 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Gauge::Handles => "handles",
            Gauge::Threads => "threads",
            Gauge::Objects => "objects",
            Gauge::Timers => "timers",
            Gauge::Ios => "ios",
            Gauge::Backings => "backings",
            Gauge::GuestBytes => "guest_bytes",
            Gauge::Translated => "translated",
            Gauge::Invalidated => "invalidated",
            Gauge::Compiled => "compiled",
            Gauge::Interpreted => "interpreted",
            Gauge::SoundStarved => "sound_starved",
        }
    }

    /// [`Gauge::ALL`] の中の位置。
    ///
    /// # 契約
    /// - 後: ALL の中のこの種類の位置 @test(any_profile_is_read_back_as_written) @flux
    #[must_use]
    #[flux_rs::spec(fn(Gauge) -> usize{v: v < 12})]
    pub const fn index(self) -> usize {
        match self {
            Gauge::Handles => 0,
            Gauge::Threads => 1,
            Gauge::Objects => 2,
            Gauge::Timers => 3,
            Gauge::Ios => 4,
            Gauge::Backings => 5,
            Gauge::GuestBytes => 6,
            Gauge::Translated => 7,
            Gauge::Invalidated => 8,
            Gauge::Compiled => 9,
            Gauge::Interpreted => 10,
            Gauge::SoundStarved => 11,
        }
    }
}

/// ある時刻の資源の量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gauges([u64; GAUGES]);

impl Gauges {
    /// 種類 `gauge` の量。
    ///
    /// # 契約
    /// - 後: 種類 `gauge` の量 @test(any_profile_is_read_back_as_written)
    ///
    /// 篩型で絞らない: 資源の量はどの値もありうる (添字は整数ではなく種類 `Gauge` で渡す)
    #[must_use]
    #[flux_rs::spec(fn(&Gauges, Gauge) -> u64)]
    pub fn get(&self, gauge: Gauge) -> u64 {
        self.0.get(gauge.index()).copied().unwrap_or(0)
    }

    /// 種類 `gauge` の量を `value` にした量。
    ///
    /// # 契約
    /// - 後: 種類 `gauge` だけを `value` にした量 @test(any_profile_is_read_back_as_written)
    ///
    /// 篩型で絞らない: 量 `value` はどの値も受け付け、種類は整数ではなく `Gauge`
    #[must_use]
    #[flux_rs::spec(fn(Gauges, Gauge, u64) -> Gauges)]
    pub fn with(mut self, gauge: Gauge, value: u64) -> Gauges {
        if let Some(slot) = self.0.get_mut(gauge.index()) {
            *slot = value;
        }
        self
    }

    /// 欄ごとの大きい方。
    ///
    /// # 契約
    /// - 後: 欄ごとに `self` と `other` の大きい方 @test(the_experience_reports_peaks_and_gaps)
    #[must_use]
    pub fn max(self, other: Gauges) -> Gauges {
        let mut out = self;
        for gauge in Gauge::ALL {
            out = out.with(gauge, self.get(gauge).max(other.get(gauge)));
        }
        out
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
