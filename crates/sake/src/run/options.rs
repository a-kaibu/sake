//! 実行の設定と結果。

use kome::{Instant, Limits};

use crate::end::End;

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。超えたら [`End::StepLimit`] で止める。
    pub step_limit: u64,
    /// kome の資源の上限。一度に実行権を借りて実行する命令の数 (`quantum`) もここで決める。
    pub limits: Limits,
    /// 音の出力装置 (ゲストの waveOutGetNumDevs と waveOutOpen が見る)。
    pub speakers: Speakers,
}

/// ゲストから見える音の出力装置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speakers {
    /// 仮想の装置が一つ (鳴らした音はホストの Speaker へ渡す)。
    #[default]
    Virtual,
    /// 装置が無い (音の装置の無い機械。CI の Windows 実機と同じ)。
    None,
}

impl Speakers {
    /// 記録の形の名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Speakers::Virtual => "virtual",
            Speakers::None => "none",
        }
    }

    /// 記録の形の名前から。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Speakers> {
        [Speakers::Virtual, Speakers::None].into_iter().find(|speakers| speakers.name() == name)
    }
}

impl Default for Options {
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT, speakers: Speakers::Virtual }
    }
}

/// 実行の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
    /// 終わったときの仮想時刻。
    pub time: Instant,
    /// ゲストのメモリの実体の内容が、同時に最も多く占めたバイト数 (メモリの予算の guest)。
    pub peak_guest_bytes: u64,
}

/// 実行ファイルと同じ所にある DLL 一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library<'a> {
    /// ファイルの名前 (大文字と小文字は区別しない)。
    pub name: &'a str,
    /// 中身。
    pub bytes: &'a [u8],
}

/// 実行するもの: 実行ファイルと、同じ所にある DLL (import の名前で探す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program<'a> {
    /// 実行ファイル。
    pub exe: &'a [u8],
    /// 同じ所の DLL。
    pub libraries: &'a [Library<'a>],
}

impl<'a> From<&'a [u8]> for Program<'a> {
    fn from(exe: &'a [u8]) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> From<&'a Vec<u8>> for Program<'a> {
    fn from(exe: &'a Vec<u8>) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> Program<'a> {
    /// DLL を伴わない実行ファイル。
    #[must_use]
    pub const fn exe(exe: &'a [u8]) -> Program<'a> {
        Program { exe, libraries: &[] }
    }
}
