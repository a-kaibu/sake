//! 古い形の ETW の提供者の 6 関数。追跡のセッションは無いので、呼び手に見えるのは引数の確かめ、番号の確かめ、書き戻す値だけ
//! (Windows 実機 guest/evtrace.golden・x64evtrace.golden)。
//!
//! 番号 (TRACEHANDLE) の下の 16 ビットはロガーの番号で、0x50 未満と 0xFFFF を受け付ける。登録の番号はその外に作るので、
//! ロガーの番号として渡しても受け付けない。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{CodeAt, HandleOut, TraceHandle};
use sake_winapi::step::{Answer, Halt};

/// 受け付けるロガーの番号の数 (ETW のロガーの最大の数)。
const LOGGERS: u64 = 0x50;
/// 既定のロガーの番号。
const DEFAULT_LOGGER: u64 = 0xFFFF;
/// 初めの登録の番号。下の 16 ビットはロガーの番号の外。
const FIRST: u64 = 0x0E70_0080;
/// 登録の番号の間隔。下の 16 ビットと [`INSTANCE`] のビットを変えない。
const STRIDE: u64 = 0x200_0000;
/// TraceEvent が ERROR_WMI_INSTANCE_NOT_FOUND を返す番号のビット。
const INSTANCE: u64 = 0x100_0000;
/// 初めの GUID ごとの登録のハンドル。
const FIRST_GUID: u32 = 0x0E80_0000;
/// WNODE_HEADER の大きさ。
const WNODE: u32 = 48;

/// 登録している提供者。
#[derive(Debug, Default, Save)]
pub struct Providers {
    /// 解いていない登録の番号。
    #[save(1)]
    live: BTreeSet<u64>,
    /// これまでに登録した数。
    #[save(2)]
    made: u32,
    /// これまでに作った GUID ごとのハンドルの数。
    #[save(3)]
    guids: u32,
}

impl Providers {
    /// 登録を足して番号を返す。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: 0 でなく、解いていないどれとも違い、ロガーの番号として受け付けない番号 @test(registrations_are_not_loggers)
    fn add(&mut self) -> Option<u64> {
        let handle = u64::from(self.made).checked_mul(STRIDE)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        self.live.insert(handle);
        Some(handle)
    }

    /// GUID ごとの登録のハンドルを一つ作る。尽きれば `None`。
    fn guid(&mut self) -> Option<u32> {
        let handle = self.guids.checked_mul(4)?.checked_add(FIRST_GUID)?;
        self.guids = self.guids.checked_add(1)?;
        Some(handle)
    }
}

/// 追跡の関数の借りる状態。
pub struct Tracer<'a> {
    /// 登録している提供者。
    pub providers: &'a mut Providers,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// `handle` の下の 16 ビットがロガーの番号として受け付けられるか。0 は受け付けない。
const fn is_logger(handle: u64) -> bool {
    let id = handle & 0xFFFF;
    handle != 0 && (id < LOGGERS || id == DEFAULT_LOGGER)
}

/// ロガーの番号を受け付けないときの 0。
const fn no_logger() -> Answer {
    Answer::fail(WinError::code::<6>(), 0)
}

/// RegisterTraceGuidsW(RequestAddress, RequestContext, ControlGuid, GuidCount, TraceGuidReg, MofImagePath, MofResourceName,
/// RegistrationHandle)。呼び戻しの手続きはセッションが無いので呼ばない。
///
/// # 契約
/// - 後: RequestAddress・ControlGuid・RegistrationHandle のどれかが NULL なら何も書かず ERROR_INVALID_PARAMETER @test(a_missing_pointer_registers_nothing)
/// - 後: 登録すれば番号と、GuidCount 個の RegHandle を書いて 0。最後のエラーは変えない @test(every_guid_gets_its_own_handle)
/// - 失敗: 変えうる providers — 番号を足した後で書き戻し先に触れられずに止まる
///
/// # Errors
/// ControlGuid・TraceGuidReg を読めない、書き戻せないなら [`Halt::Fault`]、番号が尽きれば [`Halt::Exhausted`]。
pub fn register_trace_guids(
    state: Tracer<'_>,
    (request, _, control, count, guids, _, _, out): (CodeAt, Va, Va, Number, HandleOut, Va, Va, Va),
) -> Result<Answer, Halt> {
    let Tracer { providers, mut guest } = state;
    if request.at().get() == 0 || control.get() == 0 || out.get() == 0 {
        return Ok(Answer::fail(WinError::code::<0x57>(), 0x57));
    }
    guest.read::<16>(control)?;
    let exhausted = Halt::Exhausted(kome::Resource::Objects);
    // 一つの項目は GUID の番地と RegHandle で、どちらもポインタの幅。
    let mut entry = guids.at();
    for _ in 0..count.0 {
        let pointer = guids.encoded(0);
        let field = Va::new(entry.get().wrapping_add(u32::try_from(pointer.len()).map_err(|_| exhausted)?));
        let mut guid = [0; 8];
        if let Some(read) = guid.get_mut(..pointer.len()) {
            guest.read_into(entry, read)?;
        }
        let handle = providers.guid().ok_or(exhausted)?;
        let written = guids.encoded(handle);
        guest.write(field, &written)?;
        entry = Va::new(field.get().wrapping_add(u32::try_from(written.len()).map_err(|_| exhausted)?));
    }
    let handle = providers.add().ok_or(exhausted)?;
    guest.write(out, &handle.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// UnregisterTraceGuids(RegistrationHandle)。
///
/// # 契約
/// - 後: 解いていない登録の番号なら解いて 0 (最後のエラーは変えない)、他は ERROR_INVALID_HANDLE @test(a_registration_ends_once)
///
/// # Errors
/// 止まらない。
pub fn unregister_trace_guids(state: Tracer<'_>, (handle,): (TraceHandle,)) -> Result<Answer, Halt> {
    Ok(if state.providers.live.remove(&handle.0) { Answer::new(0) } else { Answer::fail(WinError::code::<6>(), 6) })
}

/// TraceEvent(TraceHandle, EventTrace)。イベントを受け取るセッションは無いので、EventTrace は読まない。
///
/// # 契約
/// - 後: EventTrace が NULL なら ERROR_INVALID_PARAMETER。他は番号の 24 ビット目が立てば ERROR_WMI_INSTANCE_NOT_FOUND、
///   立たなければ ERROR_INVALID_HANDLE。最後のエラーは変えない @test(an_event_goes_nowhere)
///
/// # Errors
/// 止まらない。
pub const fn trace_event(_: Tracer<'_>, (handle, event): (TraceHandle, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(if event.get() == 0 {
        0x57
    } else if handle.0 & INSTANCE != 0 {
        0x1069
    } else {
        6
    }))
}

/// GetTraceEnableLevel(TraceHandle)。水準は番号の 16〜23 ビット。
///
/// # 契約
/// - 後: ロガーの番号を受け付ければ水準 (最後のエラーは変えない)、他は 0 で ERROR_INVALID_HANDLE @test(the_handle_carries_level_and_flags)
///
/// # Errors
/// 止まらない。
pub fn get_trace_enable_level(_: Tracer<'_>, (handle,): (TraceHandle,)) -> Result<Answer, Halt> {
    let [_, _, level, ..] = handle.0.to_le_bytes();
    Ok(if is_logger(handle.0) { Answer::new(u32::from(level)) } else { no_logger() })
}

/// GetTraceEnableFlags(TraceHandle)。旗は番号の上の 32 ビット。
///
/// # 契約
/// - 後: ロガーの番号を受け付ければ旗 (最後のエラーは変えない)、他は 0 で ERROR_INVALID_HANDLE @test(the_handle_carries_level_and_flags)
///
/// # Errors
/// 止まらない。
pub const fn get_trace_enable_flags(_: Tracer<'_>, (handle,): (TraceHandle,)) -> Result<Answer, Halt> {
    let [_, _, _, _, a, b, c, d] = handle.0.to_le_bytes();
    Ok(if is_logger(handle.0) { Answer::new(u32::from_le_bytes([a, b, c, d])) } else { no_logger() })
}

/// GetTraceLoggerHandle(Buffer)。Buffer は WNODE_HEADER で、番号はその HistoricalContext。
///
/// # 契約
/// - 後: NULL は ERROR_INVALID_PARAMETER、BufferSize が 48 未満は ERROR_BAD_LENGTH で、どちらも INVALID_HANDLE_VALUE (32 ビットの
///   プログラムには下の 32 ビットだけが立つ値)。
///   他は HistoricalContext (最後のエラーは変えない) @test(the_logger_comes_from_the_header)
///
/// # Errors
/// 読めなければ [`Halt::Fault`]。
pub fn get_trace_logger_handle(state: Tracer<'_>, (header,): (HandleOut,)) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    let buffer = header.at();
    let invalid = if header.is_narrow() { u64::from(u32::MAX) } else { u64::MAX };
    if buffer.get() == 0 {
        return Ok(Answer::wide(Some(WinError::code::<0x57>()), invalid));
    }
    if u32::from_le_bytes(guest.read(buffer)?) < WNODE {
        return Ok(Answer::wide(Some(WinError::code::<0x18>()), invalid));
    }
    let context = guest.read(Va::new(buffer.get().wrapping_add(8)))?;
    Ok(Answer::wide(None, u64::from_le_bytes(context)))
}
