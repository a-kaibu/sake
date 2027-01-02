//! 音の頼み方。

use super::*;

/// 音の流れ (開いた出力装置) の識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct SoundStream(pub u32);

/// PCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SoundFormat {
    /// サンプリング周波数。
    pub rate: u32,
    /// チャンネル数。
    pub channels: u16,
    /// 一サンプルの表し方。
    pub sample: SoundSample,
}

/// 一サンプルの表し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SoundSample {
    /// 0x80 を無音とする符号無しの 8 ビット。
    Unsigned8,
    /// 符号付きの 16 ビット (小さい端から)。
    Signed16,
    /// 1.0 を最大の振幅とする単精度の浮動小数点 (小さい端から)。範囲の外の値は、混ぜた後でホストが丸める。
    Float32,
}

impl SoundSample {
    /// 一サンプルのバイト数。
    ///
    /// # 契約
    /// - 後: 表し方ごとの 1・2・4 @test(sake::gui gui::the_gui_scenario_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16{v: 1 <= v && v <= 4})]
    pub const fn bytes(self) -> u16 {
        match self {
            SoundSample::Unsigned8 => 1,
            SoundSample::Signed16 => 2,
            SoundSample::Float32 => 4,
        }
    }

    /// 無音のバイト。
    ///
    /// # 契約
    /// - 後: 符号無しの 8 ビットなら 0x80、他は 0 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub const fn silence(self) -> u8 {
        match self {
            SoundSample::Unsigned8 => 0x80,
            SoundSample::Signed16 | SoundSample::Float32 => 0,
        }
    }
}

/// 流れを鳴らす速さ: 形式の周波数に掛ける、有限の正の単精度の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = |speed: &SoundSpeed| SoundSpeed::new(speed.ratio()).is_some())]
pub struct SoundSpeed(u32);

impl SoundSpeed {
    /// 形式の周波数のまま。
    pub const NORMAL: SoundSpeed = SoundSpeed(0x3F80_0000);

    /// 速さ `ratio`。
    ///
    /// # 契約
    /// - 拒む: 有限の正の数でなければ `None`
    /// - 後: `ratio` をそのまま持つ速さ @test(sake::trace sound_formats_and_speeds_are_read_back)
    #[must_use]
    pub fn new(ratio: f32) -> Option<SoundSpeed> {
        (ratio.is_finite() && ratio > 0.0).then(|| SoundSpeed(ratio.to_bits()))
    }

    /// 周波数に掛ける数。
    ///
    /// # 契約
    /// - 後: 作ったときの数 @test(sake::trace sound_formats_and_speeds_are_read_back)
    #[must_use]
    pub const fn ratio(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// 互換層が鳴らした音。仮想の時計で消費した順に、消費した時刻とともに渡す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sound {
    /// 流れを開いた。
    Open {
        /// 流れ。
        stream: SoundStream,
        /// 形式。
        format: SoundFormat,
    },
    /// サンプルを鳴らした。
    Play {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし終えた時刻 (仮想の時計)。
        at: Instant,
        /// PCM のバイト。
        bytes: Vec<u8>,
    },
    /// MIDI の音楽を鳴らし始めた。音の合成とテンポどおりの進みはホストの仕事で、ホストは [`Sound::Close`] が来るか
    /// 終わりに着くまで鳴らす。
    Music {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし始めた時刻 (仮想の時計)。
        at: Instant,
        /// 鳴らし始める所 (音楽の時刻)。
        from: Duration,
        /// 標準 MIDI ファイル (SMF、RMID の RIFF を含む) の全体。
        file: Vec<u8>,
    },
    /// MIDI の装置へメッセージを一つ送った。ホストは流れごとの合成器で鳴らす (流れは初めのメッセージで開き、
    /// [`Sound::Close`] で閉じる)。
    Midi {
        /// 流れ。
        stream: SoundStream,
        /// 送った時刻 (仮想の時計)。
        at: Instant,
        /// 状態バイトで始まる一つのメッセージか、システム専用のメッセージ (SysEx)。
        bytes: Vec<u8>,
    },
    /// 流れの音の大きさを変えた。ホストは、これからの流れの左右の音に、0xFFFF を 1 とする割合を掛ける。
    Gain {
        /// 流れ。
        stream: SoundStream,
        /// 左の大きさ。
        left: u16,
        /// 右の大きさ。
        right: u16,
    },
    /// 流れを鳴らす速さを変えた。ホストは、これから渡すサンプルを、形式の周波数に速さを掛けた周波数で鳴らす (開いたときは
    /// [`SoundSpeed::NORMAL`])。周波数の変換はホストの仕事。
    Speed {
        /// 流れ。
        stream: SoundStream,
        /// 速さ。
        speed: SoundSpeed,
    },
    /// 流れを閉じた。
    Close {
        /// 流れ。
        stream: SoundStream,
    },
    /// 出力の終端の音量を変えた。ホストは、これから鳴らす全ての流れの左右の振幅に、この倍率 (f32 のビット、1 で変えない) を掛ける。
    /// [`Sound::Volume`] の割合とは別に掛ける。
    Loudness {
        /// 左の倍率。
        left: u32,
        /// 右の倍率。
        right: u32,
    },
    /// プロセスの音の大きさを変えた。ホストは、これから鳴らす全ての流れの左右の音に、0xFFFF を 1 とする割合を掛ける。
    Volume {
        /// 左の大きさ。
        left: u16,
        /// 右の大きさ。
        right: u16,
    },
}
