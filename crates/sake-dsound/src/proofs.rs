//! 通知の対象は再生中の位置。開始時の同位置の通知と明示的な Stop は別扱い。

use crate::cases::DsoundCase;

/// DSBUFFERDESC の大きさは 0x14 が短い形、0x24 が算法つきの形、7 の装置の 0x20 と 0x28 は断り、他は止める。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_desc_shape() {
    use super::Version;
    use super::version::{Desc, DescShape, desc_shape};
    let size: u32 = kani::any();
    let eight: bool = kani::any();
    let version = if eight { Version::Eight } else { Version::Seven };
    let shape = desc_shape(version, size);
    assert_eq!(shape == Desc::Taken(DescShape::Short), size == 0x14);
    assert_eq!(shape == Desc::Taken(DescShape::WithAlgorithm), size == 0x24);
    assert_eq!(shape == Desc::Refused, !eight && (size == 0x20 || size == 0x28));
}

/// 一次バッファの旗: 測った旗の外があれば止め、一つずつの旗の答えの論理和が組の答え。
#[kani::proof]
#[kani::unwind(33)]
fn dsound_primary_flags() {
    use super::version::{DescShape, PrimaryFlags, primary_flags};
    let flags: u32 = kani::any();
    let shape = if kani::any() { DescShape::Short } else { DescShape::WithAlgorithm };
    let mut unmeasured = false;
    let mut refused = false;
    for bit in 0..32 {
        if flags >> bit & 1 != 0 {
            match bit {
                0 | 2 | 3 | 4 | 6 | 7 | 14 | 16 => {}
                1 | 5 | 8 | 9 | 15 => refused = true,
                18 => refused |= shape == DescShape::Short,
                _ => unmeasured = true,
            }
        }
    }
    let answer = primary_flags(shape, flags);
    assert_eq!(answer == PrimaryFlags::Unmeasured, unmeasured);
    assert_eq!(answer == PrimaryFlags::Refused, !unmeasured && refused);
}

/// 既定の算法はいつも受け、他の算法は 8 の装置では DSBCAPS_CTRL3D が無ければ必ず拒み、受けるのは 7 の装置だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_algorithm_verdicts() {
    use super::Version;
    use super::version::{Algorithm, Verdict, verdict};
    let (eight, positional): (bool, bool) = (kani::any(), kani::any());
    let version = if eight { Version::Eight } else { Version::Seven };
    let algorithm = match kani::any::<u8>() % 4 {
        0 => Algorithm::Default,
        1 => Algorithm::NoVirtualization,
        2 => Algorithm::Hrtf,
        _ => Algorithm::Unknown,
    };
    let given = verdict(version, positional, algorithm);
    if algorithm == Algorithm::Default {
        assert_eq!(given, Verdict::Accept);
    } else if eight {
        assert_eq!(given, if positional { Verdict::Unmeasured } else { Verdict::Invalid });
    } else {
        assert_eq!(given == Verdict::Unmeasured, algorithm == Algorithm::Hrtf);
        assert_eq!(given == Verdict::Invalid, algorithm == Algorithm::NoVirtualization && !positional);
    }
}

/// IDirectSoundBuffer8 の表は 8 の装置の二次バッファだけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_buffer8() {
    use super::Version;
    let primary: bool = kani::any();
    assert!(!super::version::buffer8(Version::Seven, primary));
    assert_eq!(super::version::buffer8(Version::Eight, primary), !primary);
}

/// 音量・パン・周波数の制御は、それぞれ別の一つのビットだけで決まる。
#[kani::proof]
#[kani::unwind(4)]
fn dsound_controls() {
    use super::version::{Control, controllable};
    let flags: u32 = kani::any();
    let given = [Control::Frequency, Control::Pan, Control::Volume].map(|control| controllable(flags, control));
    assert_eq!(given, [flags >> 5 & 1 == 1, flags >> 6 & 1 == 1, flags >> 7 & 1 == 1]);
}

/// 装置の照会: IID_IDirectSound はどちらの版も、IID_IDirectSound8 は 8 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_device_query() {
    use super::Version;
    use super::version::device_answers;
    let seven: bool = kani::any();
    let eight: bool = kani::any();
    assert_eq!(device_answers(Version::Seven, seven, eight), seven);
    assert_eq!(device_answers(Version::Eight, seven, eight), seven || eight);
}

/// 一次バッファの SetFormat は協調レベル 2 と 3 だけが受け、Lock は 0 から 3 のどれも断る。4 からは答えない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_primary_access() {
    let level: u32 = kani::any();
    match super::buffer::primary_access(level) {
        Some(access) => {
            assert!(level <= 3);
            assert_eq!(access.set_format, if level >= 2 { 0 } else { 0x8878_0046 });
            assert_eq!(access.lock, 0x8878_0046);
        }
        None => assert!(level > 3),
    }
}

/// Play の全ての引数: 予約の語が 0 で旗が 0 か 1 のときだけ受け、一次バッファのループしない再生だけを断る。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_play_looping() {
    let (primary, reserved, flags): (bool, u32, u32) = kani::any();
    let answer = super::buffer::play_looping(primary, reserved, flags);
    if reserved != 0 {
        assert_eq!(answer, Err(DsoundCase::NonzeroPlayReserved));
    } else if flags & !1 != 0 {
        assert_eq!(answer, Err(DsoundCase::OtherPlayFlags));
    } else {
        assert_eq!(answer, Ok((!primary || flags == 1).then_some(flags == 1)));
    }
}

/// GetCaps の旗は LOCSOFTWARE を必ず持ち、一次バッファだけ LOCHARDWARE を失い、他のビットは作ったときのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_caps_flags() {
    let flags: u32 = kani::any();
    let caps = super::version::caps_flags(flags);
    assert_ne!(caps & 0x8, 0);
    assert_eq!(caps & !0xC, flags & !0xC);
    assert_eq!(caps & 0x4, if flags & 1 != 0 { 0 } else { flags & 0x4 });
}


/// 音の形式の扱い: 覚える形式は値が合い、合わない整数と浮動小数は必ず拒む。3 チャンネル以上で断るのは WAVEFORMATEXTENSIBLE でない整数だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_wave_verdicts() {
    use super::wave::{Head, Samples, Verdict, consistent, verdict};
    let samples = match kani::any::<u8>() % 3 {
        0 => Samples::Integer,
        1 => Samples::Float,
        _ => Samples::Other,
    };
    let extended: Option<(u16, u16)> = kani::any();
    let head = Head { samples, extended, channels: u16::from(kani::any::<u8>()), rate: kani::any(), average: kani::any(), align: kani::any(), bits: u16::from(kani::any::<u8>()) };
    let given = verdict(head);
    let fits = consistent(head);
    if fits {
        assert!(head.channels != 0 && head.rate >= 100 && head.rate <= 200_000 && head.bits % 8 == 0);
    }
    if samples == Samples::Other {
        assert_eq!(given == Verdict::Foreign, extended.is_none() || (fits && extended.is_some_and(|(extra, valid)| extra >= 22 && valid <= head.bits)));
    } else {
        assert!(given != Verdict::Foreign);
        assert_eq!(given == Verdict::Invalid, !fits || extended.is_some_and(|(extra, valid)| extra < 22 || valid > head.bits));
    }
    if given == Verdict::Crowded {
        assert!(samples == Samples::Integer && extended.is_none() && head.channels > 2);
    }
    if given == Verdict::Narrowed {
        assert!(samples == Samples::Integer && head.bits == 16 && extended.is_some_and(|(_, valid)| valid == 8));
    }
    if given == Verdict::Direct {
        assert!(matches!(head.bits, 8 | 16 | 24 | 32) && (samples == Samples::Integer || head.bits == 32));
        assert!(extended.is_some() || head.channels <= 2);
    }
}
