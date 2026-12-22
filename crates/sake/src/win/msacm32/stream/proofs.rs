//! 変換の流れの決まり の証明。Windows 実機との照合は guest/acmstream.c の縦断試験。

use super::{Buffers, Measure, measure, plain};

/// 用意した頭は、番地が同じで、元が増えず、先が空でなく増えないときだけ変換できる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_prepared_buffers() {
    let before = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let now = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let same = before.source == now.source && before.target == now.target;
    let fits = now.given <= before.given && (1..=before.room).contains(&now.room);
    assert_eq!(before.hold(&now), same && fits);
}

/// NULL の流れはどの旗でも MMSYSERR_INVALHANDLE、他は旗が 0 のときだけ成功し、0 でなければ MMSYSERR_INVALFLAG。
#[kani::proof]
#[kani::unwind(1)]
fn acm_stream_flags() {
    let (handle, flags): (u32, u32) = (kani::any(), kani::any());
    let answer = plain(handle, flags);
    assert_eq!(answer == 5, handle == 0);
    assert_eq!(answer == 0, handle != 0 && flags == 0);
    assert!(matches!(answer, 0 | 5 | 10));
}

/// 全ての駆動部の数は圧縮と変換の数の和で、駆動部を数えない問いの答えは駆動部の数によらない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_metric_answers() {
    let (metric, codecs, converters): (u32, u16, u16) = (kani::any(), kani::any(), kani::any());
    let (codecs, converters) = (u32::from(codecs), u32::from(converters));
    let answer = measure(metric, codecs, converters);
    match metric {
        1 => assert_eq!(answer, Some(Measure::Asked(codecs + converters))),
        2 => assert_eq!(answer, Some(Measure::Asked(codecs))),
        3 => assert_eq!(answer, Some(Measure::Asked(converters))),
        _ => assert_eq!(answer, measure(metric, 0, 0)),
    }
}
