//! i386 のシステムコールの行 (guest/linux/calls.c の書式) を、同じ意味の Arm64 の行にする。

use sake_linux::abi::Abi;

/// 二つの 32 ビットの半分で書かれた 64 ビットの数。
pub(super) fn joined(low: &str, high: &str) -> i64 {
    let half = |text: &str| text.parse::<i64>().unwrap();
    half(high) << 32 | half(low) & 0xFFFF_FFFF
}

/// 開くときの旗の、Arm64 の値。
fn flags(text: &str) -> u32 {
    Abi::Arm64.open_flags(text.parse().unwrap())
}

/// 32 ビットの語の並びを渡す引数 `<…` を、符号を広げた 64 ビットの語の並びにする。番地そのもの (`0` や `16`) は変えない。
pub(super) fn widened(argument: &str) -> String {
    let Some(words) = argument.strip_prefix('<') else { return argument.to_owned() };
    let wide = words.as_bytes().chunks(8).map(|word| {
        let word = std::str::from_utf8(word).unwrap();
        // (番地の低い方からの十六進なので、7 文字目が最も上の 4 ビット)
        let negative = word[6..7] >= *"8";
        format!("{word}{}", if negative { "ffffffff" } else { "00000000" })
    });
    format!("<{}", wide.collect::<String>())
}

/// シグナルの扱い `<処理関数・旗・戻り先・シグナルの集まり` の始めの三つの欄を 64 ビットにする。
pub(super) fn action(argument: &str) -> String {
    let Some(words) = argument.strip_prefix('<') else { return argument.to_owned() };
    let (fields, set) = words.split_at(24);
    format!("{}{set}", widened(&format!("<{fields}")))
}

/// 書かせる所 `>8` (32 ビットの時刻) を、64 ビットの時刻の大きさにする。
pub(super) fn rest(argument: &str) -> &str {
    if argument == ">8" { ">16" } else { argument }
}

/// i386 の行一つの、Arm64 の行。Arm64 に同じ働きのシステムコールの無いもの (utime・utimes・futimesat・readdir・set_thread_area) は無い。
fn line(line: &str) -> Option<String> {
    let words: Vec<&str> = line.split(' ').collect();
    Some(match *words {
        ["@" | "~"] | ["436" | "439", ..] => line.to_owned(),
        ["11", name, arguments, environment] => format!("221 {name} {arguments} {environment}"),
        ["358", from, name, arguments, environment, bits] => format!("281 {from} {name} {arguments} {environment} {bits}"),
        ["172", what, value] => format!("167 {what} {value}"),
        ["174", signal, new, old, size] => format!("134 {signal} {} {old} {size}", action(new)),
        ["175", how, new, old, size] => format!("135 {how} {new} {old} {size}"),
        ["186", new, old] => format!("132 {} {old}", widened(new)),
        ["3", fd, to, count] => format!("63 {fd} {to} {count}"),
        ["4", fd, from, count] => format!("64 {fd} {from} {count}"),
        ["5", name, bits, mode] => format!("56 -100 {name} {} {mode}", flags(bits)),
        ["295", from, name, bits, mode] => format!("56 {from} {name} {} {mode}", flags(bits)),
        ["6", fd] => format!("57 {fd}"),
        ["8", name, mode] => format!("56 -100 {name} {} {mode}", 0o1101),
        ["9", old, new] => format!("37 -100 {old} -100 {new} 0"),
        ["303", from, old, to, new, bits] => format!("37 {from} {old} {to} {new} {bits}"),
        ["10", name] => format!("35 -100 {name} 0"),
        ["40", name] => format!("35 -100 {name} 512"),
        ["301", from, name, bits] => format!("35 {from} {name} {bits}"),
        ["12", name] => format!("49 {name}"),
        ["133", fd] => format!("50 {fd}"),
        ["15", name, mode] => format!("53 -100 {name} {mode}"),
        ["306", from, name, mode] => format!("53 {from} {name} {mode}"),
        ["94", fd, mode] => format!("52 {fd} {mode}"),
        ["19", fd, at, whence] => format!("62 {fd} {at} {whence}"),
        ["140", fd, high, low, _, whence] => format!("62 {fd} {} {whence}", joined(low, high)),
        ["33", name, want] => format!("48 -100 {name} {want}"),
        ["36"] => "81".to_owned(),
        ["38", old, new] => format!("38 -100 {old} -100 {new}"),
        ["353", from, old, to, new, bits] => format!("276 {from} {old} {to} {new} {bits}"),
        ["39", name, mode] => format!("34 -100 {name} {mode}"),
        ["296", from, name, mode] => format!("34 {from} {name} {mode}"),
        ["41", fd] => format!("23 {fd}"),
        ["63", fd, to] => format!("24 {fd} {to} 0"),
        ["330", fd, to, bits] => format!("24 {fd} {to} {}", flags(bits)),
        ["42", to] => format!("59 {to} 0"),
        ["331", to, bits] => format!("59 {to} {}", flags(bits)),
        ["54", fd, command, to] => format!("29 {fd} {command} {to}"),
        ["60", mask] => format!("166 {mask}"),
        ["80" | "205", count, to] => format!("158 {count} {to}"),
        ["83", to, name] => format!("36 {to} -100 {name}"),
        ["304", to, from, name] => format!("36 {to} {from} {name}"),
        ["85", name, to, count] => format!("78 -100 {name} {to} {count}"),
        ["305", from, name, to, count] => format!("78 {from} {name} {to} {count}"),
        ["92", name, size, _] => format!("45 {name} {size}"),
        ["93", fd, size, _] => format!("46 {fd} {size}"),
        ["193", name, low, high] => format!("45 {name} {}", joined(low, high)),
        ["194", fd, low, high] => format!("46 {fd} {}", joined(low, high)),
        ["106" | "195", name, _] => format!("79 -100 {name} >128 0"),
        ["107" | "196", name, _] => format!("79 -100 {name} >128 256"),
        ["300", from, name, _, bits] => format!("79 {from} {name} >128 {bits}"),
        ["108" | "197", fd, _] => format!("80 {fd} >128"),
        ["383", from, name, bits, mask, to] => format!("291 {from} {name} {bits} {mask} {to}"),
        ["141" | "220", fd, to, count] => format!("61 {fd} {to} {count}"),
        ["145", fd, pieces, count] => format!("65 {fd} {pieces} {count}"),
        ["146", fd, pieces, count] => format!("66 {fd} {pieces} {count}"),
        ["162", asked, left] => format!("101 {} {}", widened(asked), rest(left)),
        ["267", clock, bits, asked, left] => format!("115 {clock} {bits} {} {}", widened(asked), rest(left)),
        ["407", clock, bits, asked, left] => format!("115 {clock} {bits} {asked} {left}"),
        ["265", clock, to] => format!("113 {clock} {}", rest(to)),
        // (待たない poll だけを使う)
        ["168", files, count, "0"] => format!("73 {files} {count} <{} 0 0", "0".repeat(32)),
        ["180", fd, to, count, low, high] => format!("67 {fd} {to} {count} {}", joined(low, high)),
        ["181", fd, from, count, low, high] => format!("68 {fd} {from} {count} {}", joined(low, high)),
        ["183", to, count] => format!("17 {to} {count}"),
        ["187", to, from, at, count] => format!("71 {to} {from} {} {count}", widened(at)),
        ["239", to, from, at, count] => format!("71 {to} {from} {at} {count}"),
        ["221", fd, "4", bits] => format!("25 {fd} 4 {}", flags(bits)),
        ["221", fd, command, value] => format!("25 {fd} {command} {value}"),
        ["320", from, name, times, bits] => format!("88 {from} {name} {} {bits}", widened(times)),
        ["412", from, name, times, bits] => format!("88 {from} {name} {times} {bits}"),
        ["30" | "89" | "243" | "271" | "299", ..] => return None,
        _ => panic!("知らない行 {line:?}"),
    })
}

/// i386 の行 `lines` の、Arm64 の行。
pub(super) fn lines(lines: &str) -> String {
    translated(lines, line)
}

/// i386 の行 `lines` を、一行ずつ `each` で別の CPU の行にする。
pub(super) fn translated(lines: &str, each: fn(&str) -> Option<String>) -> String {
    lines.lines().filter_map(each).flat_map(|line| [line, "\n".to_owned()]).collect()
}
