//! CoCreateInstance の、オブジェクトを作る前に決まる答え (`refusal`・`Context::of`・`Refusal::answer`) の性質。Windows 実機との照合は guest/comdsound.c。

use super::{Class, Context, QuartzClass, Refusal, refusal};
use crate::win::error::WinError;

/// 全ての引数で: 測った文脈だけを受け、初期化していないスレッドは必ず CO_E_NOTINITIALIZED、作ってよいのは拒む理由が
/// 一つも無いときだけ、拒む理由が重なる組は答えずに止まる。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_activation() {
    let (initialized, null_out, word, aggregated): (bool, bool, u32, bool) = kani::any();
    let answer = refusal(initialized, null_out, word, aggregated);
    let Some(context) = Context::of(word) else {
        assert!(!matches!(word, 0 | 1 | 2 | 4 | 0x17));
        assert!(answer.is_err());
        return;
    };
    assert_eq!(context == Context::InProcess, word == 1 || word == 0x17);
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

/// 全てのクラス: 集約を断るのは DirectSound の二つだけで、quartz.dll の CreateObject へ渡す番号はクラスごとに違う。
#[kani::proof]
#[kani::unwind(7)]
fn ole32_class_rules() {
    let quartz = [Class::Quartz(QuartzClass::FilterGraph), Class::Quartz(QuartzClass::MemoryAllocator)];
    let others = [(Class::WbemLocator, false), (Class::MMDeviceEnumerator, false)];
    for (class, sound) in [(Class::DirectSound, true), (Class::DirectSound8, true), (quartz[0], false), (quartz[1], false), others[0], others[1]] {
        assert_eq!(class.refuses_aggregation(), sound);
    }
    assert_ne!(QuartzClass::FilterGraph.kind(), QuartzClass::MemoryAllocator.kind());
}
