//! 鍵の型の表の 1 番目。Xvfb の `XkbGetMap` と `XkbGetNames` の答える値。

use super::{KeyType, entry, mods};
/// 鍵の型の 0 番目から 12 番目。
pub(super) const TYPES: [KeyType; 13] = [
    KeyType {
        mods: mods(0, 0, 0x0000),
        levels: 1,
        name: 134,
        level_names: &[135],
        entries: &[
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(1, 1, 0x0000),
        levels: 2,
        name: 136,
        level_names: &[137, 138],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(3, 3, 0x0000),
        levels: 2,
        name: 139,
        level_names: &[137, 140],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(2, 2, 0x0000), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(17, 1, 0x0001),
        levels: 2,
        name: 141,
        level_names: &[137, 142],
        entries: &[
            entry(1, mods(16, 0, 0x0001), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(8, 0, 0x0002),
        levels: 2,
        name: 143,
        level_names: &[137, 125],
        entries: &[
            entry(1, mods(8, 0, 0x0002), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(64, 64, 0x0000),
        levels: 2,
        name: 144,
        level_names: &[137, 129],
        entries: &[
            entry(1, mods(64, 64, 0x0000), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(4, 4, 0x0000),
        levels: 2,
        name: 145,
        level_names: &[137, 146],
        entries: &[
            entry(1, mods(4, 4, 0x0000), 1),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(141, 5, 0x0006),
        levels: 5,
        name: 147,
        level_names: &[137, 138, 148, 149, 150],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 3),
            entry(1, mods(12, 4, 0x0002), 4),
        ],
        preserve: Some(&[mods(1, 1, 0x0000), mods(0, 0, 0x0000), mods(1, 1, 0x0000), mods(0, 0, 0x0000)]),
    },
    KeyType {
        mods: mods(129, 1, 0x0004),
        levels: 3,
        name: 151,
        level_names: &[137, 138, 152],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 2),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(129, 1, 0x0004),
        levels: 4,
        name: 153,
        level_names: &[137, 138, 148, 149],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 3),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(131, 3, 0x0004),
        levels: 4,
        name: 154,
        level_names: &[137, 138, 148, 149],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(2, 2, 0x0000), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 3),
            entry(1, mods(130, 2, 0x0004), 3),
            entry(1, mods(131, 3, 0x0004), 2),
        ],
        preserve: None,
    },
    KeyType {
        mods: mods(131, 3, 0x0004),
        levels: 4,
        name: 155,
        level_names: &[137, 138, 148, 149],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(2, 2, 0x0000), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 3),
            entry(1, mods(130, 2, 0x0004), 2),
            entry(1, mods(131, 3, 0x0004), 3),
        ],
        preserve: Some(&[mods(0, 0, 0x0000), mods(0, 0, 0x0000), mods(0, 0, 0x0000), mods(0, 0, 0x0000), mods(2, 2, 0x0000), mods(2, 2, 0x0000)]),
    },
    KeyType {
        mods: mods(145, 1, 0x0005),
        levels: 4,
        name: 156,
        level_names: &[137, 157, 148, 158],
        entries: &[
            entry(1, mods(1, 1, 0x0000), 1),
            entry(1, mods(16, 0, 0x0001), 1),
            entry(1, mods(128, 0, 0x0004), 2),
            entry(1, mods(129, 1, 0x0004), 3),
            entry(1, mods(144, 0, 0x0005), 3),
            entry(1, mods(145, 1, 0x0005), 2),
        ],
        preserve: None,
    },
];
