//! 管理の数の証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use super::{Facts, Subject, measure};

/// 全ての駆動部の数は圧縮と変換の数の和。成功する問いは相手ごとに決まり、失敗した問いは最後のエラーを変えず、知らない問いは何も書かない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_metric_answers() {
    let metric: u32 = kani::any();
    let subject = match kani::any() {
        0u8 => Subject::All,
        1 => Subject::Listed,
        2 => Subject::Opened,
        _ => Subject::Stream,
    };
    let (codecs, converters): (u16, u16) = (kani::any(), kani::any());
    let locals: (u16, u16) = (kani::any(), kani::any());
    let facts = Facts { codecs: u32::from(codecs), converters: u32::from(converters), local: [u32::from(locals.0), u32::from(locals.1)], largest: kani::any(), support: kani::any(), priority: kani::any() };
    let made = measure(metric, subject, facts);
    let asks = match subject {
        Subject::All => matches!(metric, 1..=6 | 20..=24 | 50),
        Subject::Listed => matches!(metric, 50 | 100 | 101),
        Subject::Opened => metric == 50,
        Subject::Stream => false,
    };
    assert_eq!(made.answer == 0, asks);
    assert!(made.answer == 0 || !made.clears);
    assert_eq!(made.answer == 8, !matches!(metric, 1..=6 | 20..=24 | 30 | 31 | 50 | 51 | 100 | 101));
    assert!(made.answer != 8 || made.value.is_none());
    if asks {
        let expected = match metric {
            1 => facts.codecs + facts.converters,
            2 => facts.codecs,
            3 => facts.converters,
            20 => facts.local[0] + facts.local[1],
            21 => facts.local[0],
            22 => facts.local[1],
            50 => facts.largest,
            100 => facts.support,
            101 => facts.priority,
            _ => 0,
        };
        assert_eq!(made.value, Some(expected));
        assert_eq!(made.clears, !matches!(metric, 50 | 100));
    }
}
