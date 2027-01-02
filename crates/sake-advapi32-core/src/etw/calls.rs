//! ETW の提供者の関数。

use kome::ThreadId;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{CodeAt, LargeInteger, TraceHandle};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Etw, Traits};
use crate::cases::EtwCase;

/// 特性の長さの上限 (長さの欄は 16 ビット)。
const MOST_TRAITS: u32 = 0xFFFF;
/// 答えを測った区分の数。
const CLASSES: u32 = 8;

/// 関数の借りる状態。
pub struct Providing<'a> {
    /// 登録と活動の番号。
    pub etw: &'a mut Etw,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

fn case(case: EtwCase) -> Halt {
    Halt::Refused(case.into())
}

/// ULONG を返し、`error` を最後のエラーにも置く。
const fn told(error: WinError) -> Answer {
    match error {
        WinError::SUCCESS => Answer::new(0),
        error => Answer::fail(error, error.number()),
    }
}

/// ULONG を返し、最後のエラーは変えない。
const fn returned(error: WinError) -> Answer {
    Answer::new(error.number())
}

/// `EventRegister(GUID, コールバック, 文脈, 受け取り先)`。有効にするセッションが無いのでコールバックは呼ばない。
///
/// # 契約
/// - 拒む: 書けない受け取り先
/// - 後: GUID か受け取り先が NULL なら 87。他は新しいハンドルを書いて 0 @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// 書けない受け取り先。
pub fn event_register(state: Providing<'_>, (provider, _callback, _context, out): (Va, CodeAt, Va, Va)) -> Result<Answer, Halt> {
    if provider.get() == 0 || out.get() == 0 {
        return Ok(told(WinError::INVALID_PARAMETER));
    }
    let mut guest = state.guest;
    refuse_fault(guest.writable(out, 8), EtwCase::UnwritableReceiver)?;
    let handle = state.etw.register().ok_or(case(EtwCase::HandlesExhausted))?;
    guest.write(out, &handle.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// `EventUnregister(ハンドル)`。
///
/// # 契約
/// - 後: 開いた登録を解いて 0。他は 6 で最後のエラーにも置く @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// なし。
pub fn event_unregister(state: Providing<'_>, (handle,): (TraceHandle,)) -> Result<Answer, Halt> {
    Ok(told(state.etw.unregister(handle.0)))
}

/// `EventSetInformation(ハンドル, 区分, 情報, 長さ)`。
///
/// # 契約
/// - 拒む: 中身を測っていない区分と情報、読めない特性
/// - 後: 区分、情報の NULL、ハンドル、中身の順に確かめる @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn event_set_information(state: Providing<'_>, (handle, class, at, length): (TraceHandle, Number, Va, Number)) -> Result<Answer, Halt> {
    let empty = at.get() == 0 && length.0 == 0;
    match class.0 {
        0 if !empty => Ok(returned(WinError::INVALID_PARAMETER)),
        0 => Ok(told(open_or_invalid(state.etw, handle.0))),
        2 | 3 if at.get() == 0 => Ok(returned(WinError::INVALID_PARAMETER)),
        2 => set_traits(state, handle.0, at, length.0),
        1 | 4.. if class.0 < CLASSES && empty => Ok(returned(WinError::NOT_SUPPORTED)),
        _ => Err(case(EtwCase::InformationClass)),
    }
}

fn open_or_invalid(etw: &Etw, handle: u64) -> WinError {
    if etw.is_open(handle) { WinError::SUCCESS } else { WinError::INVALID_HANDLE }
}

/// 区分 2 (提供者の特性)。
fn set_traits(state: Providing<'_>, handle: u64, at: Va, length: u32) -> Result<Answer, Halt> {
    if !state.etw.is_open(handle) {
        return Ok(told(WinError::INVALID_HANDLE));
    }
    if length > MOST_TRAITS {
        return Err(case(EtwCase::Traits));
    }
    let mut guest = state.guest;
    let len = usize::try_from(length).map_err(|_| case(EtwCase::Traits))?;
    let bytes = refuse_fault(guest.read_vec(at, len), EtwCase::UnreadableTraits)?;
    let valid = match Traits::of(&bytes) {
        Traits::Named => true,
        Traits::Corrupt => false,
        Traits::TooShort => return Ok(returned(WinError::INVALID_PARAMETER)),
        Traits::Unmeasured => return Err(case(EtwCase::Traits)),
    };
    state.etw.set_traits(handle, valid).map(told).ok_or(case(EtwCase::Traits))
}

/// `EventEnabled(ハンドル, 記述子)`。セッションが無いので常に FALSE。
///
/// # Errors
/// なし。
pub const fn event_enabled(_: Providing<'_>, _: (TraceHandle, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// `EventProviderEnabled(ハンドル, 水準, キーワード)`。セッションが無いので常に FALSE。
///
/// # Errors
/// なし。
pub const fn event_provider_enabled(_: Providing<'_>, _: (TraceHandle, Number, LargeInteger)) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// 記述子のある書き込みの答え。
fn written(etw: &Etw, handle: TraceHandle) -> Answer {
    returned(open_or_invalid(etw, handle.0))
}

/// `EventWrite(ハンドル, 記述子, 数, データ)`。
///
/// # 契約
/// - 後: 記述子が NULL なら 87、次にハンドルが開いていなければ 6、他は 0 (最後のエラーは変えない) @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// なし。
pub fn event_write(state: Providing<'_>, (handle, descriptor, _count, _data): (TraceHandle, Va, Number, Va)) -> Result<Answer, Halt> {
    if descriptor.get() == 0 {
        return Ok(returned(WinError::INVALID_PARAMETER));
    }
    Ok(written(state.etw, handle))
}

/// `EventWriteTransfer` の引数: ハンドル、記述子、活動の番号、元の番号、数、データ。
pub type Transfer = (TraceHandle, Va, Va, Va, Number, Va);

/// `EventWriteTransfer`。
///
/// # 契約
/// - 拒む: NULL の記述子
/// - 後: ハンドルが開いていなければ 6、他は 0 @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// NULL の記述子。
pub fn event_write_transfer(state: Providing<'_>, (handle, descriptor, ..): Transfer) -> Result<Answer, Halt> {
    if descriptor.get() == 0 {
        return Err(case(EtwCase::NullDescriptor));
    }
    Ok(written(state.etw, handle))
}

/// `EventWriteEx` の引数: ハンドル、記述子、絞り込み、旗、活動の番号、元の番号、数、データ。
pub type Extended = (TraceHandle, Va, LargeInteger, Number, Va, Va, Number, Va);

/// `EventWriteEx`。
///
/// # 契約
/// - 拒む: NULL の記述子
/// - 後: ハンドルが開いていなければ 6、他は 0 @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// NULL の記述子。
pub fn event_write_ex(state: Providing<'_>, (handle, descriptor, ..): Extended) -> Result<Answer, Halt> {
    if descriptor.get() == 0 {
        return Err(case(EtwCase::NullDescriptor));
    }
    Ok(written(state.etw, handle))
}

/// `EventWriteString(ハンドル, 水準, キーワード, 文字列)`。
///
/// # 契約
/// - 後: ハンドルが開いていなければ 6、次に文字列が NULL なら 87、他は 0 @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// なし。
pub fn event_write_string(state: Providing<'_>, (handle, _level, _keyword, text): (TraceHandle, Number, LargeInteger, Va)) -> Result<Answer, Halt> {
    if text.get() == 0 && state.etw.is_open(handle.0) {
        return Ok(returned(WinError::INVALID_PARAMETER));
    }
    Ok(written(state.etw, handle))
}

/// `EventActivityIdControl` の操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Get,
    Set,
    Create,
    Swap,
    CreateAndSet,
}

impl Control {
    const fn of(code: u32) -> Option<Control> {
        match code {
            1 => Some(Control::Get),
            2 => Some(Control::Set),
            3 => Some(Control::Create),
            4 => Some(Control::Swap),
            5 => Some(Control::CreateAndSet),
            _ => None,
        }
    }
}

/// `EventActivityIdControl(操作, 番号)`。
///
/// # 契約
/// - 拒む: 知らない操作で番号が NULL、読めない番号
/// - 後: 知らない操作は 87 で最後のエラーにも置き、番号が NULL なら 87 だけ返す。1 は今の番号を書き、2 は置き、3 は新しい番号を書き、
///   4 は入れ替え、5 は今の番号を書いて新しい番号を置く @test(sake::guests etwprov::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn event_activity_id_control(state: Providing<'_>, (code, at): (Number, Va)) -> Result<Answer, Halt> {
    let control = match (Control::of(code.0), at.get()) {
        (Some(control), 1..) => control,
        (Some(_), 0) => return Ok(returned(WinError::INVALID_PARAMETER)),
        (None, 1..) => return Ok(told(WinError::INVALID_PARAMETER)),
        (None, 0) => return Err(case(EtwCase::NullActivityCode)),
    };
    let Providing { etw, mut guest, thread } = state;
    let current = etw.activity(thread);
    let mut given = || refuse_fault(guest.read::<16>(at), EtwCase::UnreadableActivity);
    let (written, next) = match control {
        Control::Get => (Some(current), None),
        Control::Set => (None, Some(given()?)),
        Control::Create => (Some(etw.create().ok_or(case(EtwCase::HandlesExhausted))?), None),
        Control::Swap => (Some(current), Some(given()?)),
        Control::CreateAndSet => (Some(current), Some(etw.create().ok_or(case(EtwCase::HandlesExhausted))?)),
    };
    if let Some(activity) = written {
        refuse_fault(guest.write(at, &activity), EtwCase::UnwritableReceiver)?;
    }
    if let Some(activity) = next {
        etw.set_activity(thread, activity);
    }
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests;
