//! イベントログへ書く側の関数。

use sake_winapi::args::{Handle, Number};
pub use sake_winapi::args::{Ansi, Wide};
use sake_winapi::encoding::{Encoding, Form};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PointerList;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{FIRST, Report, Texts};
use crate::cases::EventLogCase;
use crate::opened::Opened;

/// 読む文字列の上限 (終わりの 0 を含む文字数)。この字数より長い文字列は大きさの合計の上限を超える。
const TEXT_LIMIT: usize = 32769;

/// 関数の借りる状態。
pub struct Logging<'a> {
    /// 開いた登録。
    pub sources: &'a mut Opened,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

fn case(case: EventLogCase) -> Halt {
    Halt::Refused(case.into())
}

/// 読んだ文字列。
#[derive(Clone, Copy)]
struct Read {
    /// 終わりの 0 の前の長さ。[`TEXT_LIMIT`] の中に終わりが無ければ `None`。
    length: Option<usize>,
    /// 全て ASCII か (W 版は常に真)。
    ascii: bool,
}

/// `at` の文字列を読む。
fn read(guest: &mut Guest<'_>, at: Va, encoding: Encoding) -> Result<Read, Halt> {
    Ok(match encoding {
        Encoding::Ansi => match guest.c_string(at, TEXT_LIMIT)? {
            Some(bytes) => Read { length: Some(bytes.len()), ascii: bytes.is_ascii() },
            None => Read { length: None, ascii: true },
        },
        Encoding::Wide => Read { length: guest.wide_string(at, TEXT_LIMIT)?.map(|units| units.len()), ascii: true },
    })
}

/// `RegisterEventSource(サーバー, 名前)`。
///
/// # 契約
/// - 拒む: 空でないサーバーの名前、読めない文字列
/// - 後: 名前が NULL か空なら 0 と ERROR_INVALID_PARAMETER。他は新しいハンドルで、最初の登録だけ最後のエラーを 0 にする @test(sake::guests eventsrc::the_default_host_matches_windows)
fn register(state: Logging<'_>, (server, source): (Va, Va), encoding: Encoding) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    if server.get() != 0 && refuse_fault(read(&mut guest, server, encoding), EventLogCase::UnreadableText)?.length != Some(0) {
        return Err(case(EventLogCase::RemoteServer));
    }
    let named = source.get() != 0 && refuse_fault(read(&mut guest, source, encoding), EventLogCase::UnreadableText)?.length != Some(0);
    if !named {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let (handle, first) = state.sources.add(FIRST).ok_or(case(EventLogCase::HandlesExhausted))?;
    Ok(if first { Answer::fail(WinError::SUCCESS, handle) } else { Answer::new(handle) })
}

/// `RegisterEventSourceA` と `RegisterEventSourceW`。
///
/// # Errors
/// 扱わない使い方と読めない文字列。
pub fn register_event_source<F: Form>(state: Logging<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    register(state, args, F::ENCODING)
}

/// `ReportEvent` の引数: ハンドル、種類、分類、番号、SID、文字列の数、データの大きさ、文字列、データ。
pub type Reported = (Handle, Number, Number, Number, Handle, Number, Number, PointerList, Va);

/// 文字列の配列 `strings` の `count` 個の大きさ。配列か要素が NULL なら `None`。
fn measure(guest: &mut Guest<'_>, strings: PointerList, count: u32, encoding: Encoding) -> Result<Option<Texts>, Halt> {
    let mut texts = Texts::default();
    if count == 0 {
        return Ok(Some(texts));
    }
    if strings.at.get() == 0 {
        return Ok(None);
    }
    for index in 0..count {
        let at = Va::new(u32::from_le_bytes(guest.read::<4>(strings.slot(index))?));
        if at.get() == 0 {
            return Ok(None);
        }
        let text = read(guest, at, encoding)?;
        texts = texts.with(text.length, encoding, text.ascii);
    }
    Ok(Some(texts))
}

/// `ReportEvent`。
///
/// # 契約
/// - 拒む: 読めない文字列の配列と文字列、NULL でない SID、上限の近くの ASCII の外の A の文字列
/// - 後: NULL の文字列は ERROR_INVALID_PARAMETER、他は [`Report::refusal`] で FALSE。成ると TRUE と ERROR_ENVVAR_NOT_FOUND
///   @test(sake::guests eventsrc::the_default_host_matches_windows)
fn report(state: Logging<'_>, args: Reported, encoding: Encoding) -> Result<Answer, Halt> {
    let (log, kind, _category, _id, sid, count, size, strings, data) = args;
    if sid.0 != 0 {
        return Err(case(EventLogCase::UserSid));
    }
    let mut guest = state.guest;
    let count = count.0 & 0xFFFF;
    let Some(texts) = refuse_fault(measure(&mut guest, strings, count, encoding), EventLogCase::UnreadableText)? else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    };
    let [low, high, ..] = kind.0.to_le_bytes();
    let report = Report {
        open: state.sources.is_open(log.0),
        missing_data: size.0 != 0 && data.get() == 0,
        strings: count,
        size: size.0,
        kind: u16::from_le_bytes([low, high]),
        overflowing: texts.overflowing(),
        too_large: texts.too_large(size.0).ok_or(case(EventLogCase::LongBeyondAscii))?,
    };
    Ok(match report.refusal() {
        Some(error) => Answer::fail(error, 0),
        None => Answer::fail(WinError::ENVVAR_NOT_FOUND, 1),
    })
}

/// `ReportEventA` と `ReportEventW`。
///
/// # Errors
/// 読めない文字列。
pub fn report_event<F: Form>(state: Logging<'_>, args: Reported) -> Result<Answer, Halt> {
    report(state, args, F::ENCODING)
}

/// `DeregisterEventSource(ハンドル)`。
///
/// # 契約
/// - 後: 開いた登録を解いて TRUE (最後のエラーは変えない)。他は FALSE と ERROR_INVALID_HANDLE @test(sake::guests eventsrc::the_default_host_matches_windows)
///
/// # Errors
/// なし。
pub fn deregister_event_source(state: Logging<'_>, (log,): (Handle,)) -> Result<Answer, Halt> {
    Ok(state.sources.close(log.0))
}
