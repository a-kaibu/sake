//! 通知の対象は再生中の位置。開始時の同位置の通知と明示的な Stop は別扱い。

use super::{cursor, lock, notify};
use crate::win::cases::DsoundCase;

/// 復元した総バイト数を渡し、周回数に依らず同じバイトを指すことを検査する。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_playback_cursor() {
    let total: u64 = kani::any();
    let end: u32 = kani::any();
    let once = cursor(end, total, false);
    if total < u64::from(end) {
        assert_eq!(u64::from(once), total);
    } else {
        assert_eq!(once, end);
    }
    assert_eq!(cursor(0, total, true), 0);
    let size = u32::from(kani::any::<u8>() & 31) + 1;
    let laps = u32::from(kani::any::<u8>() & 31);
    let offset = u32::from(kani::any::<u8>() & 31);
    kani::assume(offset < size);
    assert_eq!(cursor(size, u64::from(laps * size + offset), true), offset);
}

/// 正の距離を進んだ先は同じ周か直後の周の通知位置。距離が一周以下なので解は一意。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_notification_distance() {
    let [size, from, note, to]: [u32; 4] = kani::any();
    kani::assume(from < size && note < size && to < size);
    let step = notify::distance(size, from, note, true).unwrap();
    assert!(step > 0 && step <= size);
    let reached = u64::from(from) + u64::from(step);
    assert!(reached == u64::from(note) || reached == u64::from(size) + u64::from(note));
    let once = notify::distance(size, from, note, false);
    assert_eq!(once, (reached < u64::from(size)).then_some(step));
    // 折り返しを含む通常の再生と違い、明示的に後ろへ戻しても通知しない。
    let (start, total, forward) = notify::travel(kani::any(), kani::any(), kani::any(), Some((from, to)));
    assert_eq!((start, total), (from, u64::from(to)));
    assert_eq!(u64::from(step) <= forward, from < note && note <= to);
}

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

/// 出力先の 16 通りの組: 一つめの二つと、二つめの両方か無しのときだけ進み、進まないときも途中までの 0 を書く。
#[kani::proof]
#[kani::unwind(5)]
fn dsound_lock_outs() {
    let given: [bool; 4] = kani::any();
    let outs = lock::outs(given);
    assert_eq!(outs.zeroed[0], given[0]);
    assert_eq!(outs.zeroed[1], given[0] && given[1]);
    let index = if kani::any() { 2 } else { 3 };
    assert_eq!(outs.zeroed[index], given[0] && given[1] && given[index]);
    assert_eq!(outs.complete, matches!(given, [true, true, false, false] | [true, true, true, true]));
}

/// 旗の全ての値と再生中か否か: 旗なしだけが範囲を錠し、測った三つの旗は止まったバッファでだけ答えがある。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_lock_flags() {
    let flags: u32 = kani::any();
    let playing: bool = kani::any();
    let answer = lock::flags(flags, playing);
    assert_eq!(answer == lock::Flags::Range, flags == 0);
    assert_eq!(answer == lock::Flags::FromCursor, flags == 1 && !playing);
    assert_eq!(answer == lock::Flags::Invalid, (flags == 2 || flags == 4) && !playing);
}

/// 任意の長さと範囲: 二つの部分は足すと要求の長さで、どちらもバッファに収まり、重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_lock_split() {
    let [size, offset, bytes]: [u32; 3] = kani::any();
    match lock::split(size, offset, bytes) {
        None => assert!(bytes == 0 || bytes > size || offset >= size),
        Some((first, second)) => {
            assert!(first > 0 && offset < size);
            assert_eq!(u64::from(first) + u64::from(second), u64::from(bytes));
            assert!(u64::from(offset) + u64::from(first) <= u64::from(size));
            assert!(second <= offset);
            assert!(second == 0 || offset + first == size);
        }
    }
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

/// 長さは、元の長さ以上で 1 フレーム未満だけ長いフレームの倍数。フレームの大きさは再生できる形式の全て。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_frame_len() {
    let bytes: u32 = kani::any();
    for_blocks(|block| match super::frame::FrameLen::covering(bytes, block) {
        Some(len) => {
            let len = len.get();
            assert!(len >= bytes && len - bytes < u32::from(block) && len % u32::from(block) == 0);
        }
        None => assert!(u64::from(bytes) + u64::from(block) > u64::from(u32::MAX)),
    });
}

/// 位置は、元の位置以下で 1 フレーム未満だけ手前のフレームの倍数。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_frame_start() {
    let position: u32 = kani::any();
    for_blocks(|block| {
        let start = super::frame::start(position, block);
        assert!(start <= position && position - start < u32::from(block) && start % u32::from(block) == 0);
    });
}

/// 再生できる形式 (モノラル・ステレオの 8・16 ビット) のフレームの大きさの一つで `check` を呼ぶ。
fn for_blocks(check: impl Fn(u16)) {
    match kani::any::<u8>() & 3 {
        0 => check(1),
        1 => check(2),
        _ => check(4),
    }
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
