//! Windows 実機で測った番号ごとの値 (GetSystemMetrics は guest/metrics.golden、GetSysColor は guest/dcstate.golden) から、user32 の表を作る。
//!
//! 表は実機の出力だけから作り、推測で埋めない。出力が表の形に収まらなければ (同じ実行の中で値が変わる番号、測った範囲の抜けや重なり)、
//! ビルドを失敗させる。表の形は crates/sake-user32/src/frame.rs の `Metric` と同じ。
//!
//! guest/metrics.golden の行 (書き方は guest/metrics.c):
//! - fresh.I=E0 E1 E2: 新しいスレッドで番号 0、番号 I、もう一度番号 I を呼んだ後の最後のエラー。最初の行の E0 だけが 0
//!   (プロセスで最初の呼び出し) で、他の E0 は 1234 でなければならない。E1 が E2 と違う番号 (プロセスで最初の一度だけ
//!   最後のエラーを 0 にする番号) は一つだけでなければならない。
//! - first.V error=E: 主のスレッドの最初の呼び出し (番号 0)。他のスレッドの後なので、E は 1234 でなければならない。
//! - metric.I=V error=E: 番号 I の値と最後のエラー (1234 は変えない)。
//! - metric.I=varies: 実行ごとに値が変わるので呼ばない番号 (sake は断る)。
//! - changed.I=V: 二度目に読んだ値が違う番号 (在れば失敗)。
//! - again.I=V error=E: もう一度読んだ番号 (metric の行と同じでなければ失敗)。
//! - range.A..B=V error=E: A から B まで (両端を含む) の番号が同じ値と最後のエラー。
//!
//! guest/metricfirst.golden の行 (書き方は guest/metricfirst.c) は、吉里吉里2 と同じ前置きの後のプロセスで最初の
//! 呼び出しが最後のエラーを 0 にすること (`first.error`) を確かめ、区切り (`segment.`) の順に呼んだ番号と 0 にした番号
//! (`zero.`)、最後の SM_CXSIZE (`size.error`) から、一度だけの準備を共にする番号と共にしない番号を知る。
//!
//! guest/icons.golden の `icon.I=` と `cursor.I=` の行からは、LoadIconA・LoadCursorA(NULL, I) の結果の表を作る。

use std::collections::BTreeMap;
use sake_tablegen::{Lines, MARK, hex, signed, value_error};

/// SM_CXSIZE (プロセスで最初の一度だけ最後のエラーを 0 にすると分かった番号。guest/metricfirst.c が最後に呼ぶ)。
const SIZE_METRIC: i32 = 0x1E;
/// guest/metricfirst.c の区切りが飛ばす番号 (SM_CXSIZE と SM_CXSMSIZE と、実行ごとに値が変わる 0x5D)。
const SKIPPED: [i32; 3] = [SIZE_METRIC, 0x34, 0x5D];
/// guest/metricfirst.c が前置きの後で最初に呼ぶ番号 (SM_MIDEASTENABLED)。
const FIRST_AFTER_PREFIX: i32 = 0x4A;
/// GetSystemMetrics の測った番号の範囲 (両端を含む。guest/metrics.c の scan)。
const SCANNED: (i32, i32) = (-0x100, 0x2710);
/// 最後のエラーの書き方 (1234 は変えない)。
fn effect(error: u32) -> String {
    if error == MARK { "None".to_owned() } else { format!("Some(WinError::code::<{error:#x}>())") }
}

/// guest/metrics.golden・guest/metricfirst.golden・guest/oncemetricall.golden から `MEASURED_METRICS` (番号の続きごとの値と最後のエラー) と
/// `ONCE_TRIGGERS`・`ONCE_CLEAN` (プロセスで最初の一度だけ最後のエラーを 0 にする準備を共にする番号と、共にしない番号) を作る。
pub fn metrics(golden: &str, first_golden: &str, every_golden: &str) -> Result<String, String> {
    let mut first = None;
    let mut fresh: Vec<(i32, [u32; 3])> = Vec::new();
    let mut varying: Vec<i32> = Vec::new();
    let mut single: BTreeMap<i32, (i32, u32)> = BTreeMap::new();
    let mut runs: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut again: Vec<(i32, (i32, u32))> = Vec::new();
    for line in golden.lines() {
        if let Some(rest) = line.strip_prefix("fresh.") {
            let (index, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let errors: Vec<u32> = rest.split(' ').map(hex).collect::<Result<_, _>>()?;
            let errors: [u32; 3] = errors.try_into().map_err(|_| format!("エラーが三つでない行: {line}"))?;
            fresh.push((signed(index)?, errors));
        } else if let Some(rest) = line.strip_prefix("first.") {
            first = Some(value_error(rest)?);
        } else if let Some(rest) = line.strip_prefix("metric.") {
            let (index, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            if rest == "varies" {
                varying.push(signed(index)?);
            } else {
                single.insert(signed(index)?, value_error(rest)?);
            }
        } else if let Some(rest) = line.strip_prefix("again.") {
            let (index, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            again.push((signed(index)?, value_error(rest)?));
        } else if let Some(rest) = line.strip_prefix("range.") {
            let (span, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let (start, end) = span.split_once("..").ok_or_else(|| format!(".. の無い行: {line}"))?;
            let (value, error) = value_error(rest)?;
            runs.push((signed(start)?, signed(end)?, value, error));
        } else if line.starts_with("changed.") {
            return Err(format!("同じ実行の中で値が変わる番号: {line}"));
        } else if line != "metrics: exit" {
            return Err(format!("読めない行: {line}"));
        }
    }
    let (first_value, first_error) = first.ok_or("first の行が無い")?;
    if first_error != MARK || single.get(&0).map(|&(value, _)| value) != Some(first_value) {
        return Err("主のスレッドの最初の呼び出しが番号 0 の値と最後のエラー 1234 でない".to_owned());
    }
    for (index, seen) in &again {
        if single.get(index) != Some(seen) {
            return Err(format!("もう一度読んだ番号 {index:#x} が一度目と違う"));
        }
    }
    let mut once = Once::default();
    once.learn(&fresh_probes(&fresh, &single)?);
    // 続きの行は、一つずつ書いた番号を飛ばして数えた続き (guest/metrics.c の scan)。まず続きで全ての番号を埋め、
    // 一つずつ書いた番号で上書きする。
    let width = usize::try_from(i64::from(SCANNED.1).saturating_sub(i64::from(SCANNED.0)).saturating_add(1)).map_err(|error| error.to_string())?;
    let mut every: Vec<Option<(i32, u32)>> = vec![None; width];
    let slot = |index: i32| usize::try_from(i64::from(index).saturating_sub(i64::from(SCANNED.0))).ok().filter(|&slot| slot < width).ok_or_else(|| format!("測った範囲の外の番号 {index:#x}"));
    runs.sort_unstable();
    let mut next = SCANNED.0;
    for &(start, end, value, error) in &runs {
        if start < next || end < start {
            return Err(format!("続きが重なる: {start:#x}..{end:#x}"));
        }
        next = end.saturating_add(1);
        for index in start..=end {
            if !single.contains_key(&index) && !varying.contains(&index) {
                *every.get_mut(slot(index)?).ok_or("番号の場所")? = Some((value, error));
            }
        }
    }
    for (&index, &seen) in &single {
        *every.get_mut(slot(index)?).ok_or("番号の場所")? = Some(seen);
    }
    let mut merged: Vec<(i32, i32, i32, u32)> = Vec::new();
    for (index, seen) in (SCANNED.0..=SCANNED.1).zip(&every) {
        if varying.contains(&index) {
            continue;
        }
        let (value, error) = seen.ok_or_else(|| format!("測っていない番号 {index:#x}"))?;
        match merged.last_mut() {
            Some(last) if last.2 == value && last.3 == error && last.1.checked_add(1) == Some(index) => last.1 = index,
            _ => merged.push((index, index, value, error)),
        }
    }
    let mut out = String::new();
    out.item("Windows 実機で測った GetSystemMetrics の番号の続きごとの値 (guest/metrics.golden から build.rs が作る)。", format_args!("const MEASURED_METRICS: [Metric; {}] = [", merged.len()));
    for (start, end, value, error) in &merged {
        out.line(format_args!("    Metric {{ first: {start}, last: {end}, value: {value}, error: {} }},", effect(*error)));
    }
    out.line(format_args!("];"));
    once.learn(&first_probes(first_golden, &merged)?);
    let firsts = crate::firstcalls::every_first(every_golden)?;
    for (&index, first) in &firsts {
        if first.sizes { once.triggers.insert(index) } else { once.clean.insert(index) };
    }
    if let Some(both) = once.triggers.intersection(&once.clean).next() {
        return Err(format!("番号 {both:#x} が一度だけの準備を共にし、共にしない"));
    }
    let triggers: Vec<i32> = once.triggers.iter().copied().collect();
    let clean = crate::firstcalls::spans(once.clean.iter().copied());
    for (name, index) in NAMED {
        let value = merged.iter().find(|&&(start, end, _, _)| start <= index && index <= end).map(|&(_, _, value, _)| value).ok_or_else(|| format!("{name} ({index:#x}) を測っていない"))?;
        out.line(format_args!("/// {name} (番号 {index:#x}) の測った値。"));
        out.line(format_args!("const {name}: i32 = {value};"));
    }
    out.push_str(&sake_tablegen::debug_table("実行ごとに値が変わる番号 (guest/metrics.c が呼ばない)。", "const VARYING_METRICS", "i32", &varying));
    out.push_str(&sake_tablegen::debug_table("プロセスで最初の一度だけ最後のエラーを 0 にする準備を共にする番号 (guest/metrics.golden と guest/metricfirst.golden)。", "const ONCE_TRIGGERS", "i32", &triggers));
    out.push_str(&sake_tablegen::debug_table("その準備を共にしないと分かった番号の続き (両端を含む)。他の番号は分からない。", "const ONCE_CLEAN", "(i32, i32)", &clean));
    out.push_str(&crate::firstcalls::tables(&firsts));
    Ok(out)
}

/// 一度だけの準備を共にする番号 (`triggers`) と、共にしないと分かった番号 (`clean`)。
#[derive(Default)]
struct Once {
    triggers: std::collections::BTreeSet<i32>,
    clean: std::collections::BTreeSet<i32>,
}

impl Once {
    /// プロセスで、この順に呼んだ番号の列 `probes` (番号と、最後のエラーを 0 にしたか。`None` は他の理由でも 0 になり
    /// 見分けられない) から分かることを足す。最初に 0 にした番号が準備を共にし、それより前の番号は共にしない。後の番号は
    /// 分からない。
    fn learn(&mut self, probes: &[(i32, Option<bool>)]) {
        for &(index, zero) in probes {
            if zero == Some(true) {
                self.triggers.insert(index);
                break;
            }
        }
        let first_zero = probes.iter().position(|&(_, zero)| zero == Some(true));
        for &(index, _) in probes.get(..first_zero.unwrap_or(0)).unwrap_or(&[]) {
            self.clean.insert(index);
        }
    }
}

/// fresh の行 (新しいスレッドごとに番号 0、番号 I、もう一度 I) を確かめ、呼んだ順の列を返す。
fn fresh_probes(fresh: &[(i32, [u32; 3])], single: &BTreeMap<i32, (i32, u32)>) -> Result<Vec<(i32, Option<bool>)>, String> {
    let mut probes = Vec::new();
    for (at, &(index, [thread, call, again])) in fresh.iter().enumerate() {
        let want = if at == 0 { 0 } else { MARK };
        if thread != want {
            return Err(format!("新しいスレッドの番号 0 の最後のエラーが {want:#x} でない (fresh.{index:#x})"));
        }
        let (_, error) = *single.get(&index).ok_or_else(|| format!("metric の行の無い番号 {index:#x}"))?;
        if again != error {
            return Err(format!("もう一度呼んだ番号 {index:#x} の最後のエラーが metric の行と違う"));
        }
        if call != again && call != 0 {
            return Err(format!("番号 {index:#x} の最初の最後のエラーが 0 でも metric の行でもない"));
        }
        // 最初のスレッドの番号 0 はプロセスで最初の呼び出しなので、準備とは見分けられない。
        probes.push((0, if at == 0 { None } else { Some(false) }));
        // 最後のエラーを変える番号は、準備が 0 にしても上書きするので見分けられない。
        let zero = if error == MARK { Some(call == 0) } else { None };
        probes.push((index, zero));
    }
    Ok(probes)
}

/// guest/metricfirst.golden を確かめ、呼んだ順の列を返す。
fn first_probes(golden: &str, table: &[(i32, i32, i32, u32)]) -> Result<Vec<(i32, Option<bool>)>, String> {
    let lookup = |index: i32| table.iter().find(|&&(start, end, _, _)| start <= index && index <= end).map(|&(_, _, value, error)| (value, error));
    let mut lines = BTreeMap::new();
    let mut segments: Vec<(i32, i32, Vec<i32>)> = Vec::new();
    for line in golden.lines() {
        if line == "metricfirst: exit" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("segment.") {
            let (start, end) = rest.split_once("..").ok_or_else(|| format!(".. の無い行: {line}"))?;
            segments.push((signed(start)?, signed(end)?, Vec::new()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("zero.") {
            segments.last_mut().ok_or_else(|| format!("区切りの前の行: {line}"))?.2.push(signed(rest)?);
            continue;
        }
        let (name, value) = line.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        lines.insert(name, hex(value)?);
    }
    let value_of = |index: i32| lookup(index).map(|(value, _)| value.cast_unsigned());
    let wanted = [("first", value_of(FIRST_AFTER_PREFIX)), ("first.error", Some(0)), ("size", value_of(SIZE_METRIC))];
    for (name, want) in wanted {
        if lines.get(name).copied() != want {
            return Err(format!("guest/metricfirst.golden の {name} が {want:?} でない"));
        }
    }
    let mut probes = vec![(FIRST_AFTER_PREFIX, None)];
    for (start, end, zeros) in &segments {
        let step: i64 = if start <= end { 1 } else { -1 };
        let mut index = i64::from(*start);
        loop {
            let at = i32::try_from(index).map_err(|error| error.to_string())?;
            if !SKIPPED.contains(&at) {
                let (_, error) = lookup(at).ok_or_else(|| format!("測っていない番号 {at:#x}"))?;
                let zero = zeros.contains(&at);
                probes.push((at, if error == MARK || zero { Some(zero) } else { None }));
            }
            if index == i64::from(*end) {
                break;
            }
            index = index.saturating_add(step);
        }
    }
    let size = *lines.get("size.error").ok_or("size.error の行が無い")?;
    probes.push((SIZE_METRIC, Some(size == 0)));
    Ok(probes)
}

/// sake の他の所が使う、名前を付けて書き出す番号 (表に無ければビルドを失敗させる)。
const NAMED: [(&str, i32); 13] = [
    ("SM_CYCAPTION", 4),
    ("SM_CXBORDER", 5),
    ("SM_CXVSCROLL", 2),
    ("SM_CYHSCROLL", 3),
    ("SM_CXFIXEDFRAME", 7),
    ("SM_CYMENU", 15),
    ("SM_CXFRAME", 32),
    ("SM_CXMINTRACK", 34),
    ("SM_CYMINTRACK", 35),
    ("SM_CXEDGE", 45),
    ("SM_CXMAXTRACK", 59),
    ("SM_CYMAXTRACK", 60),
    ("SM_CXPADDEDBORDER", 92),
];

/// guest/icons.golden から LoadIconA・LoadCursorA (NULL のモジュール) の番号ごとの結果の表 (`LOADED_ICONS`・
/// `LOADED_CURSORS`) を作る。
///
/// 行は `icon.I=P error=E again=A same_as=S` (書き方は guest/icons.c)。二度目に違う
/// ハンドルを返す番号と、前の番号と同じハンドルを返す番号は表の形 (番号ごとに別の共有のハンドル) に収まらないので失敗。
pub fn system_icons(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (kind, name) in [("icon.", "LOADED_ICONS"), ("cursor.", "LOADED_CURSORS")] {
        let mut entries = Vec::new();
        for line in golden.lines() {
            let Some(rest) = line.strip_prefix(kind) else {
                continue;
            };
            let (id, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let (present, rest) = rest.split_once(" error=").ok_or_else(|| format!("error の無い行: {line}"))?;
            let (error, rest) = rest.split_once(" again=").ok_or_else(|| format!("again の無い行: {line}"))?;
            let (again, same) = rest.split_once(" same_as=").ok_or_else(|| format!("same_as の無い行: {line}"))?;
            if hex(again)? != 1 || hex(same)? != u32::MAX {
                return Err(format!("番号ごとに別の共有のハンドルでない: {line}"));
            }
            let loaded = match (hex(present)?, hex(error)?) {
                (1, MARK) => "Loaded::Shared".to_owned(),
                (0, MARK) => "Loaded::Null".to_owned(),
                (0, error) => format!("Loaded::Missing(WinError::code::<{error:#x}>())"),
                (present, error) => return Err(format!("表に収まらない結果 {present:#x} {error:#x}: {line}")),
            };
            entries.push(format!("({}, {loaded})", hex(id)?));
        }
        out.line(format_args!("/// Windows 実機で測った {}A(NULL, 番号) の結果 (guest/icons.golden から build.rs が作る)。", if name == "LOADED_ICONS" { "LoadIcon" } else { "LoadCursor" }));
        out.line(format_args!("const {name}: [(u32, Loaded); {}] = [{}];", entries.len(), entries.join(", ")));
    }
    Ok(out)
}

/// guest/dcstate.golden の `syscolor.NN` の行から `SYSTEM_COLORS` (GetSysColor の番号 0 からの続きの色) を作る。
/// 続きの後の番号 (と 0xFF・負の番号) は 0 で ERROR_INVALID_PARAMETER でなければならない。
pub fn system_colors(golden: &str) -> Result<String, String> {
    let mut colors = Vec::new();
    let mut ended = false;
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("syscolor.") else { continue };
        let (_, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        let (value, error) = value_error(rest)?;
        if error == MARK && !ended {
            colors.push(value.cast_unsigned());
        } else if (value, error) == (0, INVALID_PARAMETER) {
            ended = true;
        } else {
            return Err(format!("続きの色でも ERROR_INVALID_PARAMETER の 0 でもない行: {line}"));
        }
    }
    if colors.is_empty() || !ended {
        return Err("色の続きか、その後の ERROR_INVALID_PARAMETER の行が無い".to_owned());
    }
    let mut out = format!("/// GetSysColor の番号 0 から {} の色 (guest/dcstate.golden)。\npub(crate) const SYSTEM_COLORS: [u32; {}] = [", colors.len().saturating_sub(1), colors.len());
    for color in colors {
        out.push_str(&format!("{color:#010x}, "));
    }
    out.push_str("];\n");
    Ok(out)
}

/// ERROR_INVALID_PARAMETER。
const INVALID_PARAMETER: u32 = 87;
