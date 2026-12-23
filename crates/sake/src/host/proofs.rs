//! ホストへの要求の形の Kani の証明。

use kome::Instant;

use super::virtual_time::VirtualTime;
use super::{FileToken, Transfer, Work};

/// 長さを変える要求 (SetEndOfFile) はバイトを運ばない: 続きは何も済んでいないときだけ同じ要求で、少しでも済んだ後の
/// 続きは無い。任意のファイル・長さ・済んだ量。
#[kani::proof]
#[kani::unwind(1)]
fn host_resize_has_no_continuation() {
    let (file, len, done): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
    let transfer = Transfer::Resize { file: FileToken(file), len };
    match transfer.after(done) {
        Some(Transfer::Resize { file: rest_file, len: rest_len }) => {
            assert_eq!(done, 0);
            assert_eq!((rest_file.0, rest_len), (file, len));
        }
        Some(Transfer::Read { .. } | Transfer::Write { .. }) => panic!("長さを変える要求の続きが別の向き"),
        None => assert!(done != 0),
    }
}

/// 任意の時刻・仕事・眠りで、仮想の時刻は戻らず、表せる限り命令 10 ナノ秒と画素 1 ナノ秒の和だけ進む。
#[kani::proof]
#[kani::unwind(1)]
fn host_virtual_time_never_goes_back() {
    let (start, at): (u64, u64) = (kani::any(), kani::any());
    let (steps, pixels): (u32, u32) = (kani::any(), kani::any());
    let time = VirtualTime::ZERO.slept(Instant::from_nanos(start));
    assert_eq!(time.now().nanos(), start);
    let slept = time.slept(Instant::from_nanos(at));
    assert_eq!(slept.now().nanos(), if at > start { at } else { start });
    let spent = u64::from(steps) * 10 + u64::from(pixels);
    let worked = time.worked(Work { steps: u64::from(steps), pixels: u64::from(pixels) }).now().nanos();
    assert_eq!(worked, start.checked_add(spent).unwrap_or(start));
}
