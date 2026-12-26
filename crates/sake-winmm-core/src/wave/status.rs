//! MCI の WAVE の装置の状態と能力の答え。

use super::clip::Clip;
use super::play::Travel;
use crate::code::Code;
use crate::unit::Unit;
use crate::words::Track;

/// MCI_STATUS_LENGTH。
pub const STATUS_LENGTH: u32 = 1;
/// MCI_STATUS_POSITION。
pub const STATUS_POSITION: u32 = 2;
/// MCI_STATUS_NUMBER_OF_TRACKS。
pub const STATUS_TRACKS: u32 = 3;
/// MCI_STATUS_MODE。
pub const STATUS_MODE: u32 = 4;
/// MCI_STATUS_MEDIA_PRESENT。
pub const STATUS_MEDIA: u32 = 5;
/// MCI_STATUS_TIME_FORMAT。
pub const STATUS_FORMAT: u32 = 6;
/// MCI_STATUS_READY。
pub const STATUS_READY: u32 = 7;
/// MCI_STATUS_CURRENT_TRACK。
pub const STATUS_TRACK: u32 = 8;
/// MCI_WAVE_STATUS_FORMATTAG。
pub const STATUS_TAG: u32 = 0x4001;
/// MCI_WAVE_STATUS_CHANNELS。
pub const STATUS_CHANNELS: u32 = 0x4002;
/// MCI_WAVE_STATUS_SAMPLESPERSEC。
pub const STATUS_RATE: u32 = 0x4003;
/// MCI_WAVE_STATUS_AVGBYTESPERSEC。
pub const STATUS_BYTES: u32 = 0x4004;
/// MCI_WAVE_STATUS_BLOCKALIGN。
pub const STATUS_BLOCK: u32 = 0x4005;
/// MCI_WAVE_STATUS_BITSPERSAMPLE。
pub const STATUS_BITS: u32 = 0x4006;
/// MCI_WAVE_INPUT。
pub const STATUS_INPUT: u32 = 0x4007;
/// MCI_MODE_STOP。
pub const MODE_STOP: u32 = 0x020D;
/// MCI_MODE_PLAY。
pub const MODE_PLAY: u32 = 0x020E;
/// MCI_MODE_PAUSE。
pub const MODE_PAUSE: u32 = 0x0211;
/// MCI_DEVTYPE_WAVEFORM_AUDIO。
pub const DEVTYPE_WAVEFORM_AUDIO: u32 = 0x020A;

/// 答えを作る元。
#[derive(Clone, Copy, Debug)]
pub struct Info<'a> {
    /// 位置と長さの単位。
    pub unit: Unit,
    /// 開いたファイル。
    pub clip: &'a Clip,
    /// 今の位置。
    pub at: u32,
    /// 再生の状態。
    pub travel: Travel,
}

/// MCI_STATUS の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// 値。
    Value(u32),
    /// 失敗の番号。
    Fail(Code),
    /// Windows で測っていない指し方。
    Unmeasured,
}

/// ファイルを開いた WAVE の装置の、状態の項目 `item` (MCI_STATUS_* の番号) の値。
///
/// # 契約
/// - 後: 長さは全体と 1 番のトラック (他の番号は MCIERR_OUTOFRANGE)、位置は全体と始まり (0)。他の項目の番号と始まりは測っていない。全体の知らない項目は MCIERR_UNSUPPORTED_FUNCTION、入力は MCIERR_NO_WAVE_INPUT @test(answers_follow_the_item) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
#[must_use]
pub fn status(item: u32, track: Track, info: Info<'_>) -> Status {
    let Info { unit, clip, at, travel } = info;
    let block = u32::from(clip.pcm.block());
    let value = match (item, track) {
        (STATUS_LENGTH, Track::Whole | Track::Number(1)) => unit.measure(clip.len, clip.rate, block),
        (STATUS_LENGTH, Track::Number(_)) => return Status::Fail(Code::OutOfRange),
        (STATUS_POSITION, Track::Start) => 0,
        (_, Track::Number(_) | Track::Start) => return Status::Unmeasured,
        (STATUS_POSITION, Track::Whole) => unit.measure(at, clip.rate, block),
        (STATUS_MODE, Track::Whole) => match travel {
            Travel::Stopped { .. } => MODE_STOP,
            Travel::Paused { .. } => MODE_PAUSE,
            Travel::Playing { .. } => MODE_PLAY,
        },
        (STATUS_TRACKS | STATUS_MEDIA | STATUS_READY | STATUS_TRACK | STATUS_TAG, Track::Whole) => 1,
        (STATUS_FORMAT, Track::Whole) => unit.word(),
        (STATUS_CHANNELS, Track::Whole) => u32::from(clip.pcm.channels()),
        (STATUS_RATE, Track::Whole) => clip.pcm.rate(),
        (STATUS_BYTES, Track::Whole) => clip.rate,
        (STATUS_BLOCK, Track::Whole) => block,
        (STATUS_BITS, Track::Whole) => u32::from(clip.pcm.bits()),
        (STATUS_INPUT, Track::Whole) => return Status::Fail(Code::NoWaveInput),
        (_, Track::Whole) => return Status::Fail(Code::UnsupportedFunction),
    };
    Status::Value(value)
}

/// 状態の値 `mode` の名前。
///
/// # 契約
/// - 後: MCI_MODE_PLAY は playing、MCI_MODE_PAUSE は paused、他 (MCI_MODE_STOP) は stopped @test(answers_follow_the_item)
///
/// 篩型で絞らない: 値はどれでも (選ぶだけ)
#[must_use]
pub const fn mode_name(mode: u32) -> &'static str {
    match mode {
        MODE_PLAY => "playing",
        MODE_PAUSE => "paused",
        _ => "stopped",
    }
}

/// WAVE の装置の能力の項目 `item` (MCI_GETDEVCAPS_* の番号) の値。
///
/// # 契約
/// - 拒む: 測っていない項目なら `None`
/// - 後: 録音・動画・取り出しはできず、入力の数は 0、出力の数は 1、装置の種類は WAVE、他はできる @kani(mci_capabilities) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
#[must_use]
pub const fn capability(item: u32) -> Option<u32> {
    match item {
        1 | 3 | 7 | 0x4001 => Some(0),
        2 | 5 | 6 | 8 | 9 | 0x4002 => Some(1),
        4 => Some(DEVTYPE_WAVEFORM_AUDIO),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Code, Info, MODE_PAUSE, MODE_PLAY, MODE_STOP, STATUS_LENGTH, STATUS_MODE, STATUS_POSITION, Status, Track, Travel, Unit, mode_name, status};
    use crate::wave::clip::Clip;
    use crate::wave::pcm::{Pcm, WaveFormat};

    fn clip() -> Clip {
        let pcm = Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 8000, avg: 8000, block: 1, bits: 8 }).unwrap();
        Clip { pcm, rate: 8000, data: vec![0; 4000], len: 4000 }
    }

    fn answer(item: u32, track: Track, travel: Travel) -> Status {
        status(item, track, Info { unit: Unit::Millis, clip: &clip(), at: 800, travel })
    }

    /// 長さ・位置・状態と、その名前。
    #[test]
    fn answers_follow_the_item() {
        let stopped = Travel::Stopped { at: 800 };
        assert_eq!(answer(STATUS_LENGTH, Track::Whole, stopped), Status::Value(500));
        assert_eq!(answer(STATUS_LENGTH, Track::Number(2), stopped), Status::Fail(Code::OutOfRange));
        assert_eq!(answer(STATUS_POSITION, Track::Whole, stopped), Status::Value(100));
        assert_eq!(answer(STATUS_MODE, Track::Whole, Travel::Paused { at: 0 }), Status::Value(MODE_PAUSE));
        assert_eq!(answer(STATUS_MODE, Track::Number(1), stopped), Status::Unmeasured);
        assert_eq!([MODE_PLAY, MODE_PAUSE, MODE_STOP].map(mode_name), ["playing", "paused", "stopped"]);
    }

    proptest! {
        /// どの値の名前も三つのどれか。
        #[test]
        fn every_mode_has_a_name(mode in any::<u32>()) {
            prop_assert!(["playing", "paused", "stopped"].contains(&mode_name(mode)));
        }

        /// どの項目と対象でも答えは一つに決まり、値の位置は長さを越えない。
        #[test]
        fn every_item_answers(item in any::<u32>(), at in 0..=4000_u32) {
            let clip = clip();
            let info = Info { unit: Unit::Bytes, clip: &clip, at, travel: Travel::Stopped { at } };
            if let Status::Value(value) = status(STATUS_POSITION, Track::Whole, info) {
                prop_assert!(value <= clip.len);
            }
            let other = status(item, Track::Whole, info);
            prop_assert!(other != Status::Unmeasured);
        }
    }
}
