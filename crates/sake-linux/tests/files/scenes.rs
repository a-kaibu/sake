//! 乱数の場面: 照合するシステムコールの行の作り方 (guest/linux/calls.c の書式)。

use std::fmt::Write as _;

use proptest::prelude::*;

/// 名前。深さ 2 までの木と、`.`・`..`・後ろの `/`・長すぎる名前。`..` は場面のディレクトリの外へ出ない形だけ。
pub(super) fn name() -> impl Strategy<Value = String> {
    let short = || prop::sample::select(vec!["a", "b", "c"]);
    let ending = prop_oneof![8 => Just(""), 2 => Just("/"), 1 => Just("//"), 1 => Just("/."), 1 => Just("/..")];
    prop_oneof![
        8 => short().prop_map(str::to_owned),
        8 => (short(), short()).prop_map(|(a, b)| format!("{a}/{b}")),
        2 => (short(), short(), short()).prop_map(|(a, b, c)| format!("{a}/{b}/{c}")),
        2 => (short(), ending).prop_map(|(a, end)| format!("{a}{end}")),
        1 => (short(), short()).prop_map(|(a, b)| format!("./{a}//{b}")),
        1 => (short(), short()).prop_map(|(a, b)| format!("{a}/../{b}")),
        1 => Just(".".to_owned()),
        1 => Just(String::new()),
        1 => (250..260usize).prop_map(|len| "n".repeat(len)),
        1 => (250..260usize).prop_map(|len| format!("a/{}/", "n".repeat(len))),
        1 => (4090..4100usize).prop_map(|len| "./".repeat(len / 2) + if len % 2 == 1 { "a" } else { "" }),
    ]
}

/// 開くときの旗。
fn open_flags() -> impl Strategy<Value = u32> {
    let rare = prop::sample::subsequence(vec![0o200u32, 0o400, 0o2000, 0o4000, 0o10000, 0o200_000, 0o400_000, 0o1_000_000, 0o2_000_000, 0o4_010_000], 0..3);
    (0..3u32, any::<bool>(), any::<bool>(), prop::bool::weighted(0.2), rare).prop_map(|(access, create, large, truncate, rare)| {
        rare.iter().fold(access, |all, one| all | one) | if create { 0o100 } else { 0 } | if large { 0o100_000 } else { 0 } | if truncate { 0o1000 } else { 0 }
    })
}

/// 乱数のシステムコール一つの行。
pub(super) fn operation() -> impl Strategy<Value = String> {
    let name = || name().prop_map(|name| format!("'{name}"));
    let fd = || prop_oneof![12 => 3..7i32, 1 => 0..1i32, 1 => prop::sample::select(vec![-1i32, 7, 900, 1024])];
    let from = || prop_oneof![3 => Just(-100i32), 2 => 3..7i32, 1 => Just(-1i32)];
    let mode = || prop_oneof![4 => prop::sample::select(vec![0o755u32, 0o644, 0o700]), 2 => 0..0o1000u32, 1 => 0..0o20000u32];
    let place = || prop_oneof![6 => 0..20i64, 2 => prop::sample::select(vec![4094i64, 4096, 5000, 8192, 0x7FFF_FFFE, 0x7FFF_FFFF, 0x8000_0000, 5_000_000_000]), 1 => -3..0i64];
    let data = || prop::sample::select(vec!["x", "hello", "0123456789"]);
    let halves = |at: i64| format!("{} {}", at & 0xFFFF_FFFF, (at >> 32) & 0xFFFF_FFFF);
    let status = prop::sample::select(vec![0u32, 0o2000, 0o100_000, 0o1_000_000, 0o2_000_000, 1, 2]);
    let names = prop_oneof![
        8 => (name(), open_flags(), mode()).prop_map(|(name, flags, mode)| format!("5 {name} {flags} {mode}")),
        4 => (from(), name(), open_flags(), mode()).prop_map(|(from, name, flags, mode)| format!("295 {from} {name} {flags} {mode}")),
        1 => (name(), mode()).prop_map(|(name, mode)| format!("8 {name} {mode}")),
        6 => (name(), mode()).prop_map(|(name, mode)| format!("39 {name} {mode}")),
        2 => (from(), name(), mode()).prop_map(|(from, name, mode)| format!("296 {from} {name} {mode}")),
        3 => (prop_oneof![4 => prop::sample::select(vec!["'a", "'b", "'c", "'a/b", "'b/", "'c/a", "'"]).prop_map(str::to_owned), 1 => (120..135usize).prop_map(|len| format!("'{}", "t".repeat(len)))], from(), name()).prop_map(|(to, from, name)| format!("304 {to} {from} {name}")),
        3 => (from(), name(), from(), name(), prop_oneof![4 => Just(0u32), 2 => Just(0x400u32), 1 => Just(1u32)]).prop_map(|(from, old, to, new, flags)| format!("303 {from} {old} {to} {new} {flags}")),
        3 => (from(), name(), prop_oneof![3 => Just(0u32), 3 => Just(0x200u32), 1 => Just(1u32)]).prop_map(|(from, name, flags)| format!("301 {from} {name} {flags}")),
        6 => (from(), name(), from(), name(), prop_oneof![4 => Just(0u32), 2 => Just(1u32), 1 => Just(8u32)]).prop_map(|(from, old, to, new, flags)| format!("353 {from} {old} {to} {new} {flags}")),
        3 => (from(), name(), mode()).prop_map(|(from, name, mode)| format!("306 {from} {name} {mode}")),
        2 => (from(), name(), 0..9u32, prop::sample::select(vec![0u32, 0x100, 0x200, 1])).prop_map(|(from, name, want, flags)| format!("439 {from} {name} {want} {flags}")),
        3 => name().prop_map(|name| format!("12 {name}")),
        2 => (from(), name(), prop_oneof![4 => 0..12i32, 1 => Just(200i32), 1 => Just(-1i32)]).prop_map(|(from, name, len)| format!("305 {from} {name} >{} {len}", len.max(0))),
        3 => (name(), place()).prop_map(move |(name, size)| format!("193 {name} {}", halves(size))),
    ];
    let states = prop_oneof![
        3 => (from(), name(), prop_oneof![2 => Just(0u32), 2 => Just(0x100u32), 1 => Just(0x1000u32), 1 => Just(0x200u32)]).prop_map(|(from, name, flags)| format!("300 {from} {name} >96 {flags}")),
        1 => name().prop_map(|name| format!("106 {name} >64")),
        1 => fd().prop_filter("標準入力の持ち主は、試験の道具の使う人", |fd| *fd != 0).prop_map(|fd| format!("108 {fd} >64")),
        2 => (from(), name(), prop::sample::select(vec![0u32, 0x100, 0x1000, 0x2000, 0x6000, 0x200]), prop::sample::select(vec![0u32, 0x7FF, 0x8000_0000])).prop_map(|(from, name, flags, mask)| format!("383 {from} {name} {flags} {mask} >256")),
        // (名前の長さは置き場所で違うので、いつも足りる長さか 0)
        1 => prop::sample::select(vec![0u32, 200]).prop_map(|len| format!("183 >{len} {len}")),
    ];
    let transfers = prop_oneof![
        3 => fd().prop_map(|fd| format!("6 {fd}")),
        1 => fd().prop_map(|fd| format!("133 {fd}")),
        1 => (fd(), mode()).prop_filter("標準入力の権限は変えない", |(fd, _)| *fd != 0).prop_map(|(fd, mode)| format!("94 {fd} {mode}")),
        4 => (fd(), 0..12u32).prop_map(|(fd, len)| format!("3 {fd} >{len} {len}")),
        // 途中から触れられない番地。
        1 => fd().prop_map(|fd| format!("3 {fd} 16 4")),
        5 => (fd(), data()).prop_map(|(fd, data)| format!("4 {fd} '{data} {}", data.len())),
        2 => (fd(), 0..12u32, place()).prop_map(move |(fd, len, at)| format!("180 {fd} >{len} {len} {}", halves(at))),
        2 => (fd(), data(), place()).prop_map(move |(fd, data, at)| format!("181 {fd} '{data} {} {}", data.len(), halves(at))),
        4 => (fd(), place(), 0..6u32).prop_map(|(fd, at, whence)| format!("140 {fd} {} {} >8 {whence}", (at >> 32) & 0xFFFF_FFFF, at & 0xFFFF_FFFF)),
        2 => (fd(), -3..20i32, 0..6u32).prop_map(|(fd, at, whence)| format!("19 {fd} {at} {whence}")),
        // (2 GiB を超える長さは、カーネルの版で答えが違う。files::resizing_a_descriptor_far_matches_linux が確かめる)
        2 => (fd(), place()).prop_map(move |(fd, size)| format!("194 {fd} {}", halves(size.min(0x7FFF_FFFF)))),
        // (同じファイルの重なる範囲へ写した結果は、カーネルの CPU の写し方で変わるので、写す先は先に終わりへ動かす)
        2 => (3..7i32, fd(), 0..12u32).prop_map(|(to, from, len)| format!("19 {to} 0 2\n187 {to} {from} 0 {len}")),
        1 => (3..7i32, fd(), 0..12u32).prop_map(|(to, from, len)| format!("19 {to} 0 2\n239 {to} {from} <0200000000000000 {len}")),
    ];
    let descriptors = prop_oneof![
        2 => prop::sample::select(vec![0o4000u32, 0o2_004_000]).prop_map(|flags| format!("331 >8 {flags}")),
        2 => (3..7i32).prop_map(|fd| format!("41 {fd}")),
        2 => (3..7i32, prop_oneof![6 => 3..8i32, 1 => Just(1024i32), 1 => Just(-1i32)], prop::sample::select(vec![0u32, 0o2_000_000, 1])).prop_map(|(fd, to, flags)| format!("330 {fd} {to} {flags}")),
        1 => (3..7i32, 3..8i32).prop_map(|(fd, to)| format!("63 {fd} {to}")),
        1 => (3..7i32, prop::sample::select(vec![0u32, 1030]), prop_oneof![4 => 3..9i32, 1 => Just(1024i32), 1 => Just(-1i32)]).prop_map(|(fd, command, from)| format!("221 {fd} {command} {from}")),
        2 => (fd(), prop::sample::select(vec![1u32, 3, 4000])).prop_map(|(fd, command)| format!("221 {fd} {command} 0")),
        1 => (3..7i32, 0..4u32).prop_map(|(fd, value)| format!("221 {fd} 2 {value}")),
        // (パイプが待たないように、待たない印は外さない)
        2 => (3..7i32, status).prop_map(|(fd, flags)| format!("221 {fd} 4 {}", flags | 0o4000)),
        1 => (3..7i32, prop::sample::select(vec![0x541Bu32, 0x5450, 0x5451, 0x5401])).prop_map(|(fd, command)| format!("54 {fd} {command} >4")),
        2 => (3..7u8, prop::sample::select(vec!["ffff", "0100", "0400", "0000", "4501"])).prop_map(|(fd, events)| format!("168 <{fd:02x}000000{events}0000 1 0")),
        1 => (3..7u32, 3..8u32, prop::sample::select(vec![0u32, 4, 1])).prop_map(|(first, last, flags)| format!("436 {first} {last} {flags}")),
        1 => mode().prop_map(|mask| format!("60 {mask}")),
    ];
    prop_oneof![8 => names, 3 => states, 6 => transfers, 4 => descriptors]
}

/// パイプの読み書き。長さはページの端数と境目に寄せ、番地は途中から触れられないものを混ぜる。
pub(super) fn piping() -> impl Strategy<Value = String> {
    let len = || prop_oneof![4 => 0..20u32, 3 => 4080..4110u32, 2 => 8180..8200u32, 3 => 0..20_000u32, 1 => 60_000..70_000u32];
    // (その先に触れられない番地が続くまでの長さと、頼む長さ)
    let range = move || (len(), prop_oneof![2 => Just(None), 1 => len().prop_map(Some)]).prop_map(|(near, asked)| (near, asked.unwrap_or(near)));
    prop_oneof![
        6 => range().prop_map(|(near, asked)| format!("4 4 ^{near} {asked}")),
        6 => range().prop_map(|(near, asked)| format!("3 3 ^{near} {asked}")),
        2 => (0..5000u32).prop_map(|len| format!("3 3 >{len} {len}")),
        3 => (range(), range(), prop::sample::select(vec!["145 3", "146 4"])).prop_map(|((near, len), (next, more), call)| format!("{call} [{near}:{len},{next}:{more} 2")),
        2 => (0..5000i64, len()).prop_map(|(at, len)| format!("187 4 5 <{} {len}", words(u32::try_from(at).unwrap()))),
        1 => Just("54 3 21531 >4".to_owned()),
        1 => Just("168 <04000000040000000300000001000000 2 0".to_owned()),
    ]
}

/// 32 ビットの数の、番地の低い方からの十六進。
pub(super) fn words(value: u32) -> String {
    value.to_le_bytes().iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// 時刻を変える頼みの行。
pub(super) fn touching() -> impl Strategy<Value = String> {
    const NOW: u32 = 0x3FFF_FFFF;
    let nanos = || prop_oneof![4 => Just(0u32), 2 => Just(NOW), 2 => Just(NOW - 1), 2 => 0..1_000_000u32, 1 => prop::sample::select(vec![999_999u32, 1_000_000, 999_999_999, 1_000_000_000, 0x8000_0000, u32::MAX])];
    let seconds = || prop::sample::select(vec![0u32, 1, 1_000_000_000, 0x7FFF_FFFF, 0x8000_0000, u32::MAX]);
    let pairs = move || (seconds(), nanos(), seconds(), nanos());
    let narrow = move || prop_oneof![1 => Just("0".to_owned()), 1 => Just("16".to_owned()), 8 => pairs().prop_map(|(a, b, c, d)| format!("<{}", [a, b, c, d].map(words).concat()))];
    let wide = move || (pairs(), prop::sample::select(vec![0u32, 1, u32::MAX]), prop::sample::select(vec![0u32, 5])).prop_map(|((a, b, c, d), high, above)| format!("<{}", [a, high, b, above, c, 0, d, 0].map(words).concat()));
    let name = || prop_oneof![9 => name().prop_map(|name| format!("'{name}")), 1 => Just("0".to_owned())];
    let from = || prop_oneof![2 => Just(-100i32), 2 => 3..7i32, 1 => Just(-1i32)];
    let flags = || prop_oneof![4 => Just(0u32), 3 => Just(0x100u32), 1 => Just(0x200u32)];
    prop_oneof![
        1 => (name(), prop_oneof![1 => Just("0".to_owned()), 4 => (seconds(), seconds()).prop_map(|(a, b)| format!("<{}", [a, b].map(words).concat()))]).prop_map(|(name, at)| format!("30 {name} {at}")),
        2 => (name(), narrow()).prop_map(|(name, at)| format!("271 {name} {at}")),
        1 => (from(), name(), narrow()).prop_map(|(from, name, at)| format!("299 {from} {name} {at}")),
        5 => (from(), name(), narrow(), flags()).prop_map(|(from, name, at, flags)| format!("320 {from} {name} {at} {flags}")),
        2 => (3..7i32, narrow()).prop_map(|(fd, at)| format!("320 {fd} 0 {at} 0")),
        2 => (from(), name(), wide(), flags()).prop_map(|(from, name, at, flags)| format!("412 {from} {name} {at} {flags}")),
    ]
}

/// ディレクトリの列挙の行。
pub(super) fn listing() -> impl Strategy<Value = String> {
    let fd = || prop_oneof![8 => 3..5i32, 1 => 0..8i32, 1 => Just(-1i32)];
    let room = || prop_oneof![3 => 0..100u32, 2 => 100..400u32, 2 => Just(2048u32)];
    let call = || prop::sample::select(vec![220u32, 141]);
    let short = || prop::sample::select(vec!["a", "b", "c", "a/a", "a/b", "a/c", "long-name", "a/long-name"]);
    prop_oneof![
        6 => (call(), fd(), room()).prop_map(|(call, fd, room)| format!("{call} {fd} >{room} {room}")),
        // (書ける所が足りない)
        2 => (call(), fd(), 0..100u32).prop_map(|(call, fd, room)| format!("{call} {fd} ^{room} 2048")),
        2 => fd().prop_map(|fd| format!("89 {fd} >300 1")),
        1 => (fd(), 0..30u32).prop_map(|(fd, room)| format!("89 {fd} ^{room} 1")),
        3 => (fd(), prop_oneof![6 => 0..20i64, 1 => prop::sample::select(vec![i64::MAX, i64::MAX - 1, 0x7FFF_FFFF, -1])], 0..3u32).prop_map(|(fd, at, whence)| format!("140 {fd} {} {} >8 {whence}", at >> 32, at & 0xFFFF_FFFF)),
        2 => short().prop_map(|name| format!("5 '{name} 65 420")),
        1 => short().prop_map(|name| format!("39 '{name} 493")),
        2 => short().prop_map(|name| format!("10 '{name}")),
        1 => short().prop_map(|name| format!("40 '{name}")),
        3 => (short(), short()).prop_map(|(from, to)| format!("38 '{from} '{to}")),
        1 => (short(), short()).prop_map(|(from, to)| format!("9 '{from} '{to}")),
        1 => prop::sample::select(vec![".", "a"]).prop_map(|name| format!("5 '{name} 65536 0")),
    ]
}
