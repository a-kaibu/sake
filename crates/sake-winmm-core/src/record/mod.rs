//! 録音の関数 (waveIn と midiIn) の、録音の装置の無い機械の答え (guest/recording.golden)。sake の機械に録音の装置は無い。

pub mod caps;
pub mod cases;
pub mod handle;
pub mod header;
pub mod open;

#[cfg(test)]
mod tests;

/// MMSYSERR_NOERROR。
const NOERROR: u32 = 0;
/// MMSYSERR_BADDEVICEID。
const BADDEVICEID: u32 = 2;
/// MMSYSERR_INVALHANDLE。
const INVALHANDLE: u32 = 5;
/// MMSYSERR_INVALFLAG。
const INVALFLAG: u32 = 10;
/// MMSYSERR_INVALPARAM。
const INVALPARAM: u32 = 11;

/// 録音の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// waveIn。
    Wave,
    /// midiIn。
    Midi,
}
