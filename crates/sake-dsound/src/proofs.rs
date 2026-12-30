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
