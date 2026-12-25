//! CoCreateInstance の、オブジェクトを作る前に決まる答え (`refusal`・`Context::of`・`Refusal::answer`) の性質。Windows 実機との照合は guest/comdsound.c。

use super::{Aggregation, Class, Context, QuartzClass, Refusal, refusal};
use crate::win::error::WinError;

/// 全ての引数で: 測った文脈だけを受け、初期化していないスレッドは必ず CO_E_NOTINITIALIZED、作ってよいのは拒む理由が
/// 一つも無いときだけ、拒む理由が重なる組は答えずに止まる。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_activation() {
    let (initialized, null_out, word, aggregated): (bool, bool, u32, bool) = kani::any();
    let answer = refusal(initialized, null_out, word, aggregated);
    let Some(context) = Context::of(word) else {
        assert!(!matches!(word, 0 | 1 | 2 | 4 | 5 | 0x17));
        assert!(answer.is_err());
        return;
    };
    assert_eq!(context == Context::InProcess, word == 1 || word == 5 || word == 0x17);
    assert_eq!(context == Context::LocalServer, word == 4);
    if !initialized {
        assert_eq!(answer.is_err(), null_out);
        if !null_out {
            assert!(matches!(answer, Ok(Some(refused)) if refused.answer() == 0x8004_01F0));
        }
        return;
    }
    let reasons = u8::from(null_out) + u8::from(context != Context::InProcess) + u8::from(aggregated);
    assert_eq!(answer.is_err(), reasons > 1);
    assert_eq!(matches!(answer, Ok(None)), reasons == 0);
    if let Ok(Some(refused)) = answer {
        let expected = if null_out { 0x8007_0057 } else if aggregated { 0x8004_0110 } else { 0x8004_0154 };
        assert_eq!(refused.answer(), expected);
        if let Refusal::NotRegistered(error) = refused {
            assert_eq!(error == WinError::INVALID_PARAMETER, word == 4);
        }
    }
}

/// クラスの全て: 集約を断るのは DirectSound の二つ、外側を見ないのは WIC の工場だけで、quartz.dll の CreateObject へ渡す番号はクラスごとに違う。
#[kani::proof]
#[kani::unwind(10)]
fn ole32_class_rules() {
    for (class, aggregation) in [
        (Class::DirectSound, Aggregation::Refused),
        (Class::DirectSound8, Aggregation::Refused),
        (Class::Quartz(QuartzClass::FilterGraph), Aggregation::Unmeasured),
        (Class::Quartz(QuartzClass::MemoryAllocator), Aggregation::Unmeasured),
        (Class::TaskbarList, Aggregation::Unmeasured),
        (Class::WebBrowser, Aggregation::Unmeasured),
        (Class::WbemLocator, Aggregation::Unmeasured),
        (Class::MMDeviceEnumerator, Aggregation::Unmeasured),
        (Class::ImagingFactory, Aggregation::Ignored),
    ] {
        assert_eq!(class.aggregation(), aggregation);
    }
    assert_ne!(QuartzClass::FilterGraph.kind(), QuartzClass::MemoryAllocator.kind());
}
