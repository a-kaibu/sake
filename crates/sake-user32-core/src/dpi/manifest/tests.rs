//! manifest の DPI の設定の読み方。

use proptest::prelude::*;

use super::declared;
use crate::dpi::calls::Process;
use crate::dpi::context::Context;

fn settings(inner: &str) -> String {
    format!("<assembly><application><windowsSettings>{inner}</windowsSettings></application></assembly>")
}

#[test]
fn every_measured_manifest_decides_the_measured_awareness() {
    let measured = [
        ("<dpiAware>true</dpiAware>", Context::SYSTEM),
        ("<dpiAware>true/pm</dpiAware>", Context::PER_MONITOR),
        ("<dpiAware>per monitor</dpiAware>", Context::PER_MONITOR),
        ("<dpiAware>false</dpiAware>", Context::UNAWARE),
        ("<a:dpiAwareness xmlns:a='x'>system</a:dpiAwareness>", Context::SYSTEM),
        ("<dpiAwareness>PerMonitor</dpiAwareness>", Context::PER_MONITOR),
        ("<dpiAware>true</dpiAware><dpiAwareness>unaware</dpiAwareness>", Context::UNAWARE),
        ("<dpiAwareness>unknown, PerMonitorV2, PerMonitor</dpiAwareness>", Context::PER_MONITOR_V2),
    ];
    for (inner, context) in measured {
        assert_eq!(declared(&settings(inner)).expect("測った値"), Some(Process::of(context)), "{inner}");
    }
    let scaled = Process { thread: Context::UNAWARE, window: Context::GDI_SCALED };
    assert_eq!(declared(&settings("<gdiScaling>true</gdiScaling>")).expect("測った値"), Some(scaled));
}

proptest! {
    #[test]
    fn a_manifest_without_the_settings_decides_nothing(text in "[a-zA-Z <>/=]{0,80}") {
        let decides = text.contains("dpiAware") || text.contains("gdiScaling");
        if !decides {
            prop_assert_eq!(declared(&text).expect("設定が無い"), None);
        }
    }
}
