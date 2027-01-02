//! 表示灯と操作の設定。Xvfb の `XkbGetIndicatorMap` と `XkbGetControls` の答える値。

use super::{Controls, Indicator, Mods, indicator, mods};
/// 群ごとの対応。
pub(crate) const GROUP_COMPAT: [Mods; 4] = [mods(0, 0, 0x0000), mods(128, 128, 0x0000), mods(128, 128, 0x0000), mods(128, 128, 0x0000)];

/// 実際の灯りがある表示灯。
pub(crate) const REAL_INDICATORS: u32 = 0x7ff;

/// 表示灯の番号順の、点く条件。
pub(crate) const INDICATORS: [Indicator; 32] = [
    indicator([128, 0, 0, 4], mods(2, 2, 0x0000), 0x0),
    indicator([128, 0, 0, 4], mods(16, 0, 0x0001), 0x0),
    indicator([0, 0, 0, 4], mods(0, 0, 0x0080), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([128, 0, 0, 4], mods(1, 1, 0x0000), 0x0),
    indicator([128, 8, 254, 0], mods(0, 0, 0x0000), 0x0),
    indicator([32, 0, 0, 0], mods(0, 0, 0x0000), 0x10),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
    indicator([0, 0, 0, 0], mods(0, 0, 0x0000), 0x0),
];

/// `XkbGetControls` の答えの 8 バイト目からの欄。
pub(crate) const CONTROLS: Controls = Controls {
    bytes: [1, 1, 1, 0, 0, 0, 0, 0],
    words: [0, 0, 660, 40, 300, 300, 160, 40, 30, 30],
    mouse_keys_curve: 500,
    access_words: [3311, 120, 16, 0, 0],
    longs: [0x1e, 0x0, 0x13a1],
    per_key_repeat: [0, 255, 255, 255, 223, 255, 251, 191, 250, 223, 255, 239, 255, 237, 255, 255, 159, 255, 255, 255, 255, 255, 255, 255, 255, 247, 255, 255, 255, 255, 255, 255],
};
