//! 位置・通知の距離・錠の範囲の証明。

use crate::cursor::{Clocked, Scan, Seek, distance, position, travel};
use crate::{lock, play};

/// 復元した総バイト数を渡し、周回数に依らず同じバイトを指すことを検査する。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_playback_cursor() {
    let total: u64 = kani::any();
    let end: u32 = kani::any();
    let once = position(end, total, false);
    if total < u64::from(end) {
        assert_eq!(u64::from(once), total);
    } else {
        assert_eq!(once, end);
    }
    assert_eq!(position(0, total, true), 0);
    let size = u32::from(kani::any::<u8>() & 31) + 1;
    let laps = u32::from(kani::any::<u8>() & 31);
    let offset = u32::from(kani::any::<u8>() & 31);
    kani::assume(offset < size);
    assert_eq!(position(size, u64::from(laps * size + offset), true), offset);
}

/// 正の距離を進んだ先は同じ周か直後の周の通知位置。距離が一周以下なので解は一意。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_notification_distance() {
    let [size, from, note, to]: [u32; 4] = kani::any();
    kani::assume(from < size && note < size && to < size);
    let step = distance(Scan { size, from, looping: true }, note).unwrap();
    assert!(step > 0 && step <= size);
    let reached = u64::from(from) + u64::from(step);
    assert!(reached == u64::from(note) || reached == u64::from(size) + u64::from(note));
    let once = distance(Scan { size, from, looping: false }, note);
    assert_eq!(once, (reached < u64::from(size)).then_some(step));
    // 折り返しを含む通常の再生と違い、明示的に後ろへ戻しても通知しない。
    let (start, total, forward) = travel(Clocked { cursor: kani::any(), total: kani::any(), advanced: kani::any() }, Some(Seek { from, to }));
    assert_eq!((start, total), (from, u64::from(to)));
    assert_eq!(u64::from(step) <= forward, from < note && note <= to);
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

/// 旗の全ての値: 下の二つのビットだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_lock_flags() {
    let flags: u32 = kani::any();
    let answer = lock::mode(flags);
    assert_eq!(answer.is_some(), flags <= 3);
    if let Some(mode) = answer {
        assert_eq!(mode.from_cursor, flags == 1 || flags == 3);
        assert_eq!(mode.entire, flags >= 2);
    }
}

/// Play の全ての引数: 受けるのは予約の語が 0 の時だけで、繰り返すのは旗の一番下のビットが立つ時だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_play() {
    let buffer = match kani::any::<u8>() {
        0 => play::Buffer::Primary,
        1 => play::Buffer::Deferred,
        _ => play::Buffer::Plain,
    };
    let [reserved, priority, flags]: [u32; 3] = kani::any();
    if let Ok(looping) = play::looping(buffer, play::Asked { reserved, priority, flags }) {
        assert_eq!(reserved, 0);
        assert_eq!(looping, flags & 1 != 0);
    }
}

/// 任意の長さと範囲: 二つの部分は足すと要求の長さで、どちらもバッファに収まり、重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_lock_split() {
    let [size, offset, bytes]: [u32; 3] = kani::any();
    match lock::split(size, lock::Held { at: offset, len: bytes }) {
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

/// 長さは、元の長さ以上で 1 フレーム未満だけ長いフレームの倍数。フレームの大きさは再生できる形式の全て。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_frame_len() {
    let bytes: u32 = kani::any();
    for_blocks(|block| match crate::frame::FrameLen::covering(bytes, block) {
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
        let start = crate::frame::start(position, block);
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

/// GetCaps の旗は LOCSOFTWARE を必ず持ち、一次バッファだけ LOCHARDWARE を失い、他のビットは作ったときのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_caps_flags() {
    let flags: u32 = kani::any();
    let caps = crate::caps::caps_flags(flags);
    let deferred = flags & 0x4_0001 == 0x4_0000;
    assert_eq!(caps & 0x8, if deferred { flags & 0x8 } else { 0x8 });
    assert_eq!(caps & !0xC, flags & !0xC);
    assert_eq!(caps & 0x4, if flags & 1 != 0 { 0 } else { flags & 0x4 });
}

/// 音量・パン・周波数の制御は、それぞれ別の一つのビットだけで決まる。
#[kani::proof]
#[kani::unwind(4)]
fn dsound_controls() {
    use crate::access::{Control, controllable};
    let flags: u32 = kani::any();
    let given = [Control::Frequency, Control::Pan, Control::Volume].map(|control| controllable(flags, control));
    assert_eq!(given, [flags >> 5 & 1 == 1, flags >> 6 & 1 == 1, flags >> 7 & 1 == 1]);
}

/// 一次バッファの SetFormat は協調レベル 2 と 3 だけが受け、Lock は 0 から 3 のどれも断る。4 からは答えない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_primary_access() {
    let level: u32 = kani::any();
    match crate::access::primary_access(level) {
        Some(access) => {
            assert!(level <= 3);
            assert_eq!(access.set_format, if level >= 2 { 0 } else { 0x8878_0046 });
            assert_eq!(access.lock, 0x8878_0046);
        }
        None => assert!(level > 3),
    }
}

/// 音の形式の扱い: 覚える形式は値が合い、合わない整数と浮動小数は必ず拒む。3 チャンネル以上で断るのは WAVEFORMATEXTENSIBLE でない整数だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_wave_verdicts() {
    use crate::wave::{Head, Samples, Verdict, consistent, verdict};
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

/// 装置の照会: IID_IDirectSound はどちらの版も、IID_IDirectSound8 は 8 だけ。
#[kani::proof]
#[kani::unwind(17)]
fn dsound_device_query() {
    use crate::com::{IID_IDIRECTSOUND, IID_IDIRECTSOUND8, device_answers};
    use crate::object::Version;
    let iid: [u8; 16] = kani::any();
    assert_eq!(device_answers(Version::Seven, iid), iid == IID_IDIRECTSOUND);
    assert_eq!(device_answers(Version::Eight, iid), iid == IID_IDIRECTSOUND || iid == IID_IDIRECTSOUND8);
}

/// DSBUFFERDESC の大きさは 0x14 が短い形、0x24 が算法つきの形、7 の装置の 0x20 と 0x28 は断り、他は止める。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_desc_shape() {
    use crate::creation::desc::{Desc, DescShape, desc_shape};
    let size: u32 = kani::any();
    let shape = desc_shape(size);
    assert_eq!(shape == Desc::Taken(DescShape::Short), size == 0x14);
    assert_eq!(shape == Desc::Taken(DescShape::WithAlgorithm), size == 0x24);
    assert_eq!(shape == Desc::Refused, size != 0x14 && size != 0x24);
}

/// 旗だけの断りは、定義の無い旗と置き場所の旗の矛盾を必ず含み、7 の装置の効果の旗は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_buffer_flags() {
    use crate::creation::desc::DescShape;
    use crate::creation::flags::{Asked, flag_refusal};
    use crate::object::Version;
    let flags: u32 = kani::any();
    let shape = if kani::any() { DescShape::Short } else { DescShape::WithAlgorithm };
    let version = if kani::any() { Version::Eight } else { Version::Seven };
    let made = flag_refusal(Asked { version, shape, flags }).is_none();
    if flags & !0xFE3FF != 0 || flags & 0xC == 0xC || (flags & 0x4_0000 != 0 && flags & 0xC != 0) {
        assert!(!made);
    }
    if version == Version::Seven && flags & 0x2200 != 0 {
        assert!(!made);
    }
    if flags & !0x1_40DD == 0 && flags & 0xC != 0xC && (flags & 1 != 0 || flags & 0x50 != 0x50) {
        assert!(made);
    }
}

/// 効果の旗の無いバッファは大きさで断らず、CTRLFX の最小は 150 ミリ秒分。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_effect_sizes() {
    use crate::creation::flags::{Sized, effect_refusal};
    let (flags, bytes): (u32, u32) = (kani::any(), kani::any());
    let refusal = effect_refusal(Sized { flags, bytes, rate: 22050, align: 2 });
    if flags & 0x2200 == 0 {
        assert!(refusal.is_none());
    } else if flags & 0x200 != 0 && bytes < 6614 {
        assert!(refusal.is_some());
    } else if flags & 4 == 0 {
        assert!(refusal.is_none());
    }
}

/// 3D の算法の扱いは、指定した算法の種類と、CTRL3D のある二次バッファかで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_algorithm_verdicts() {
    use crate::creation::desc::{Algorithm, Fallback, Verdict, verdict};
    let flags: u32 = kani::any();
    let algorithm = match kani::any::<u8>() % 4 {
        0 => Algorithm::Default,
        1 => Algorithm::NoVirtualization,
        2 => Algorithm::Hrtf,
        _ => Algorithm::Unknown,
    };
    let spatial = flags & 0x11 == 0x10;
    let named = matches!(algorithm, Algorithm::NoVirtualization | Algorithm::Hrtf);
    let given = verdict(flags, algorithm);
    assert_eq!(given == Verdict::Invalid, named && !spatial);
    if let Verdict::Accept(fallback) = given {
        assert_eq!(fallback != Fallback::Silent, algorithm == Algorithm::Hrtf);
        assert_eq!(fallback == Fallback::AtPlay, algorithm == Algorithm::Hrtf && flags & 0x4_0000 != 0);
        assert!(fallback.created() == 0 || fallback.played() == 0);
    }
}

/// IDirectSoundBuffer8 の表は 8 の装置の二次バッファだけ。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_buffer8() {
    use crate::object::Version;
    let primary: bool = kani::any();
    assert!(!crate::creation::desc::buffer8(Version::Seven, primary));
    assert_eq!(crate::creation::desc::buffer8(Version::Eight, primary), !primary);
}
