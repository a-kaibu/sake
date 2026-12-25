//! かつてゲストが落ちたホストの振る舞い。

use sake_host_fake::{CancelPolicy, Timing};

/// 振る舞いの性質試験がかつて落とした (縮めた) ホストの振る舞いと、そのときのゲスト (名前が `guest` で始まるゲスト)。
pub struct Regression {
    pub guest: &'static str,
    pub latency: u64,
    pub timing: Timing,
    pub cancel: CancelPolicy,
    pub duplicate: bool,
    pub step_cost: u64,
    pub utc: u64,
    pub bias: i32,
}

impl Regression {
    /// この振る舞いのホスト。
    pub const fn behavior(&self) -> sake_host_fake::Behavior {
        sake_host_fake::Behavior {
            latency: kome::Duration::from_nanos(self.latency),
            timing: self.timing,
            chunk: None,
            fail: None,
            cancel: self.cancel,
            duplicate: self.duplicate,
            step_cost: kome::Duration::from_nanos(self.step_cost),
            halt_after: None,
            wall: sake::host::WallClock { utc: self.utc, bias: self.bias },
        }
    }
}

/// かつて落ちた振る舞い (それぞれのゲストの試験の proptest-regressions から写した)。
pub const REGRESSIONS: [Regression; 17] = [
    Regression { guest: "capture", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 980, utc: 119_014_471_550_000_000, bias: 555 },
    Regression { guest: "devbitmap", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 481, utc: 137_631_895_040_000_000, bias: -750 },
    Regression { guest: "devcaps", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 134_394_349_750_000_000, bias: -480 },
    Regression { guest: "fontselect", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 133_520_187_700_000_000, bias: 150 },
    Regression { guest: "insertmenu", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 132_117_315_690_000_000, bias: -390 },
    Regression { guest: "menustate", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 150, utc: 120_549_140_500_000_000, bias: -465 },
    Regression { guest: "monitors", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 210, utc: 129_095_282_420_000_000, bias: -615 },
    Regression { guest: "namedmutex", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 120_765_553_050_000_000, bias: -825 },
    Regression { guest: "oncedraw", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 646, utc: 137_480_397_180_000_000, bias: 60 },
    Regression { guest: "onceinput", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 14, utc: 137_542_338_900_000_000, bias: 525 },
    Regression { guest: "oncemisc", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 7, utc: 122_628_930_380_000_000, bias: 375 },
    Regression { guest: "oncesetitem", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 1, utc: 122_560_904_840_000_000, bias: -810 },
    Regression { guest: "sdlwindow", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 222, utc: 122_931_428_690_000_000, bias: 510 },
    Regression { guest: "seh", latency: 28860, timing: Timing::Unannounced, cancel: CancelPolicy::Honor, duplicate: true, step_cost: 1997, utc: 119_027_870_630_000_000, bias: -165 },
    Regression { guest: "showframed", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 30, utc: 134_035_073_820_000_000, bias: 45 },
    Regression { guest: "track", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 3, utc: 135_137_448_270_000_000, bias: 75 },
    Regression { guest: "wintext", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 0, utc: 136_438_678_440_000_000, bias: -255 },
];
