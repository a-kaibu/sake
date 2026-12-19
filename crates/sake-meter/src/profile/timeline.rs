//! 時系列の出来事の行 (`event`)。
//!
//! ```text
//! event <実時間> <仮想の時刻> frame <ウィンドウ> <幅> <高さ>
//! event <実時間> <仮想の時刻> input <move|down|up|wheel|keydown|keyup>
//! event <実時間> <仮想の時刻> sound-open <流れ> <周波数> <一秒のバイト数>
//! event <実時間> <仮想の時刻> sound <流れ> <バイト数>
//! event <実時間> <仮想の時刻> starved <流れ>
//! event <実時間> <仮想の時刻> gauges handles=3 threads=1 …   (全ての欄を Gauge::ALL の順に)
//! event <実時間> <仮想の時刻> call <モジュール!名前> <EAX|-> <最後のエラー|?|-> <引数,…|->\t<呼び出し元>
//! event <実時間> <仮想の時刻> stop <アドレス>\t<終わり方>\t<枠;枠;…>
//! ```
//!
//! 数は十進、アドレスと EAX と引数は `0x` の十六進。すぐ戻らなかった呼び出しは EAX と最後のエラーが `-`、
//! 最後のエラーを読めなかった呼び出しは最後のエラーが `?`。

use core::fmt::Write as _;

use super::{SEPARATOR, clean, word};
use crate::event::{Gauge, Gauges, InputKind, Mark, Returned, Timed};

/// 出来事の行にする。
///
/// # 契約
/// - 後: `event` で始まる一行 ([`read`] が同じ出来事に読み戻す。名前の区切りの文字は `_` にする) @test(any_profile_is_read_back_as_written)
#[must_use]
pub fn write(timed: &Timed) -> String {
    let mut line = format!("event {} {} ", timed.wall_ns, timed.at_ns);
    let _ = match &timed.mark {
        Mark::Frame { window, width, height } => write!(line, "frame {window} {width} {height}"),
        Mark::Input(kind) => write!(line, "input {}", kind.name()),
        Mark::SoundOpen { stream, rate, bytes_per_second } => write!(line, "sound-open {stream} {rate} {bytes_per_second}"),
        Mark::Sound { stream, bytes } => write!(line, "sound {stream} {bytes}"),
        Mark::SoundStarved { stream } => write!(line, "starved {stream}"),
        Mark::Gauges(gauges) => {
            let fields: Vec<String> = Gauge::ALL.iter().map(|gauge| format!("{}={}", gauge.name(), gauges.get(*gauge))).collect();
            write!(line, "gauges {}", fields.join(" "))
        }
        Mark::Call { api, caller, args, returned } => {
            let (eax, error) = match returned {
                Returned::Value { eax, last_error } => (format!("{eax:#x}"), last_error.map_or_else(|| "?".to_owned(), |error| error.to_string())),
                Returned::Later => ("-".to_owned(), "-".to_owned()),
            };
            let args = if args.is_empty() { "-".to_owned() } else { args.iter().map(|arg| format!("{arg:#x}")).collect::<Vec<_>>().join(",") };
            write!(line, "call {} {eax} {error} {args}\t{}", word(api), clean(caller))
        }
        Mark::Stop { eip, reason, stack } => {
            let stack: Vec<String> = stack.iter().map(|frame| clean(frame)).collect();
            write!(line, "stop {eip:#x}\t{}\t{}", clean(reason), stack.join(";"))
        }
    };
    line
}

/// 出来事の行を読む。
///
/// # 契約
/// - 拒む: `event` で始まらない、知らない種類、値が読めない・足りない・多ければ `None`
/// - 後: 時刻を添えた出来事 @test(any_profile_is_read_back_as_written) @test(a_broken_profile_names_its_line)
#[must_use]
pub fn read(line: &str) -> Option<Timed> {
    let rest = line.strip_prefix("event ")?;
    let (head, tail) = match rest.split_once('\t') {
        Some((head, tail)) => (head, Some(tail)),
        None => (rest, None),
    };
    let mut fields = head.split(' ');
    let wall_ns = fields.next()?.parse().ok()?;
    let at_ns = fields.next()?.parse().ok()?;
    let kind = fields.next()?;
    let values: Vec<&str> = fields.collect();
    let mark = match (kind, values.as_slice(), tail) {
        ("frame", [window, width, height], None) => Mark::Frame { window: window.parse().ok()?, width: width.parse().ok()?, height: height.parse().ok()? },
        ("input", [name], None) => Mark::Input(*InputKind::ALL.iter().find(|kind| kind.name() == *name)?),
        ("sound-open", [stream, rate, bytes], None) => Mark::SoundOpen { stream: stream.parse().ok()?, rate: rate.parse().ok()?, bytes_per_second: bytes.parse().ok()? },
        ("sound", [stream, bytes], None) => Mark::Sound { stream: stream.parse().ok()?, bytes: bytes.parse().ok()? },
        ("starved", [stream], None) => Mark::SoundStarved { stream: stream.parse().ok()? },
        ("gauges", fields, None) => Mark::Gauges(read_gauges(fields)?),
        ("call", [api, eax, error, args], Some(caller)) => read_call(api, eax, error, args, caller)?,
        ("stop", [eip], Some(tail)) => {
            let (reason, stack) = tail.split_once('\t')?;
            let stack = if stack.is_empty() { Vec::new() } else { stack.split(SEPARATOR).map(str::to_owned).collect() };
            Mark::Stop { eip: hex(eip)?, reason: reason.to_owned(), stack }
        }
        _ => return None,
    };
    Some(Timed { wall_ns, at_ns, mark })
}

/// `0x` の十六進を読む。
///
/// # 契約
/// - 拒む: `0x` で始まらないか、u32 の十六進でなければ `None`
/// - 後: 値
///
/// 篩型で絞らない: 読んだ値は文章に応じた任意の値
#[flux_rs::spec(fn(&str) -> Option<u32>)]
fn hex(text: &str) -> Option<u32> {
    u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// 資源の量の欄 (全ての種類を順に) を読む。
///
/// # 契約
/// - 拒む: 欄の数か名前の順が [`Gauge::ALL`] と違う、値が読めなければ `None`
/// - 後: 資源の量
///
/// 篩型で絞らない: 切れ端はどの長さも受け付け、欄の数が種類の数と違えば `None` で拒む (全関数)
#[flux_rs::spec(fn(&[&str]) -> Option<Gauges>)]
fn read_gauges(fields: &[&str]) -> Option<Gauges> {
    if fields.len() != Gauge::ALL.len() {
        return None;
    }
    let mut gauges = Gauges::default();
    for (field, gauge) in fields.iter().zip(Gauge::ALL) {
        let (name, value) = field.split_once('=')?;
        if name != gauge.name() {
            return None;
        }
        gauges = gauges.with(gauge, value.parse().ok()?);
    }
    Some(gauges)
}

/// API の呼び出しの欄を読む。
///
/// # 契約
/// - 拒む: EAX と最後のエラーの片方だけが `-`、値が読めなければ `None`
/// - 後: API の呼び出し
fn read_call(api: &str, eax: &str, error: &str, args: &str, caller: &str) -> Option<Mark> {
    let returned = match (eax, error) {
        ("-", "-") => Returned::Later,
        (eax, "?") => Returned::Value { eax: hex(eax)?, last_error: None },
        (eax, error) => Returned::Value { eax: hex(eax)?, last_error: Some(error.parse().ok()?) },
    };
    let args = if args == "-" { Vec::new() } else { args.split(',').map(hex).collect::<Option<Vec<u32>>>()? };
    Some(Mark::Call { api: api.to_owned(), caller: caller.to_owned(), args, returned })
}
