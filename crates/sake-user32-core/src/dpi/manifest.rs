//! manifest の dpiAware・dpiAwareness・gdiScaling が決める、始めのプロセスの意識 (guest/dpimani*.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::step::Halt;

use super::calls::Process;
use super::context::Context;

sake_core::cases! {
    /// manifest の DPI の設定の、扱わない形。
    DpiManifestCase {
        Value = "測っていない値の dpiAware か dpiAwareness",
    }
}

/// 要素 `name` (名前空間の接頭辞は問わない) の最初の中身。
fn element<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.split('<').skip(1).find_map(|tag| {
        let (head, body) = tag.split_once('>')?;
        let written = head.split_whitespace().next()?;
        let local = written.rsplit_once(':').map_or(written, |(_, local)| local);
        (local == name).then_some(body)
    })
}

/// dpiAwareness の並びの、最初の知っている語の意識。
fn listed(value: &str) -> Option<Context> {
    value.split(',').map(str::trim).find_map(|word| {
        let known = [("system", Context::SYSTEM), ("permonitor", Context::PER_MONITOR), ("permonitorv2", Context::PER_MONITOR_V2), ("unaware", Context::UNAWARE)];
        known.iter().find(|(name, _)| word.eq_ignore_ascii_case(name)).map(|&(_, context)| context)
    })
}

/// dpiAware の値の意識。
fn aware(value: &str) -> Option<Context> {
    let known = [("true", Context::SYSTEM), ("true/pm", Context::PER_MONITOR), ("per monitor", Context::PER_MONITOR), ("false", Context::UNAWARE)];
    known.iter().find(|(name, _)| value.trim().eq_ignore_ascii_case(name)).map(|&(_, context)| context)
}

/// manifest `text` の決めるプロセスの意識。設定が無ければ `None`。dpiAwareness は dpiAware に勝つ。
///
/// # Errors
///
/// 測っていない値。
///
/// # 契約
/// - 後: guest/dpimani*.golden の意識 @test(every_measured_manifest_decides_the_measured_awareness)
pub fn declared(text: &str) -> Result<Option<Process>, Halt> {
    let chosen = match (element(text, "dpiAwareness"), element(text, "dpiAware")) {
        (Some(value), _) => Some(listed(value)),
        (None, Some(value)) => Some(aware(value)),
        (None, None) => None,
    };
    if let Some(context) = chosen {
        return context.map(|context| Some(Process::of(context))).ok_or_else(|| Halt::Refused(Case::from(DpiManifestCase::Value)));
    }
    let scaled = element(text, "gdiScaling").is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
    Ok(scaled.then_some(Process { thread: Context::UNAWARE, window: Context::GDI_SCALED }))
}
