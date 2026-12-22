//! Windows 実機の出力 guest/spi.golden (書き方は guest/spi.c) から、SystemParametersInfoA の表
//! (`OUT_DIR/spi_table.rs`) を作る。
//!
//! 行は `NAME.ACTION=R error=E words: W..`: 操作 ACTION の答え R と最後のエラー E (1234 は変えない) と、0xEE で埋めた
//! 出力先の書き換わった最後のバイトまでの 4 バイトずつ。NAME で呼び方が分かる:
//! - get: uiParam 0 で読む単純な操作。unknown: 無い操作。どちらも `SPI_SIMPLE` に入れる。
//! - first: 吉里吉里2 と同じ前置き (GetSystemMetrics を含む) の後の最初の SystemParametersInfoA。準備を GetSystemMetrics と
//!   共にするので最後のエラーは変えず (1234)、他は同じ操作の get の行と同じでなければならない。
//!
//! guest/spifirst.golden・spiwork.golden (書き方は guest/spifirst.c) の行 `NAME=V` と `NAME.error=E` からは、プロセスで最初の user32 の関数と
//! しての SystemParametersInfoA([`FIRST_ACTIONS`]) が最後のエラーを 0 にし (`spi`)、その後の最初の GetSystemMetrics が 0 に
//! しない (`metric`)、最初の SPI_GETNONCLIENTMETRICS が 0 にし (`nonclient`)、その後の最初の SM_CXSIZE が 0 にしない
//! (`size`) ことを確かめ、`SPI_FIRST` を作る。
//! - param: uiParam [`PARAM_MEASURED`] で読む。get の行と同じでなければならない。
//! - flags: fWinIni [`FLAGS_MEASURED`] で読む。get の行と同じ語を書き、最後のエラーを変えない (答えは `SPI_FLAGS` に入れる)。
//! - null: 出力先が NULL。何も書かず失敗しなければならない。
//! - nonclient.344 と nonclient.340: NONCLIENTMETRICSA の二つの大きさ。最初に呼んだ行の最後のエラーは 0、他は 1234。
//!   340 の中身は 344 の中身の最後の語 (iPaddedBorderWidth) を除いたものでなければならない。
//! - nonclient.param100 と nonclient.344.again: uiParam を変えても、二度目も、344 の中身と同じでなければならない。
//! - nonclient.size0・size100・null: 失敗して最後のエラーを変えず、cbSize の外を書いてはならない。
//! - iconfont.60・iconfont.0・iconmetrics・minimized・animation: 構造の中身。

use crate::indexed::hex;
use std::collections::BTreeMap;
use crate::emit::table;

/// ゲストが呼ぶ前に置く最後のエラー (これが残れば変えない)。
const MARK: u32 = 1234;
/// guest/spi.c の param の行の uiParam。
const PARAM_MEASURED: u32 = 4;
/// guest/spi.c の flags の行の fWinIni (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)。
const FLAGS_MEASURED: u32 = 3;
/// SPI_GETNONCLIENTMETRICS。
const NONCLIENT: u32 = 0x29;
/// プロセスで最初の user32 の関数として測った操作と、その golden の名前 (guest/spifirst.c は SPI_GETWHEELSCROLLLINES、
/// guest/spiwork.c は SPI_GETWORKAREA)。
pub const FIRST_ACTIONS: [(u32, &str); 2] = [(0x68, "spifirst"), (0x30, "spiwork")];

/// guest/spifirst.golden の `NAME.error=E` の E。
///
/// # 契約
/// - 拒む: 行が無いか 16 進でなければ `Err`
/// - 後: その最後のエラー
fn first_error(golden: &str, name: &str) -> Result<u32, String> {
    let prefix = format!("{name}.error=");
    let line = golden.lines().find_map(|line| line.strip_prefix(prefix.as_str())).ok_or_else(|| format!("{prefix} の行が無い"))?;
    hex(line)
}

/// 一つの行。
struct Line {
    action: u32,
    result: u32,
    error: u32,
    words: Vec<u32>,
}

/// # 契約
/// - 拒む: 書き方の違う行なら `Err`
/// - 後: 名前と、操作・答え・最後のエラー・書いた語
fn parse(line: &str) -> Result<(String, Line), String> {
    let (head, words) = line.split_once(" words:").ok_or_else(|| format!("words の無い行: {line}"))?;
    let (head, error) = head.split_once(" error=").ok_or_else(|| format!("error の無い行: {line}"))?;
    let (head, result) = head.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
    let (name, action) = head.rsplit_once('.').ok_or_else(|| format!("操作の無い行: {line}"))?;
    let words = words.split_whitespace().map(hex).collect::<Result<Vec<u32>, String>>()?;
    Ok((name.to_owned(), Line { action: hex(action)?, result: hex(result)?, error: hex(error)?, words }))
}

/// # 契約
/// - 後: 1234 なら "None"、他は `Some(WinError::code::<E>())`
fn effect(error: u32) -> String {
    if error == MARK { "None".to_owned() } else { format!("Some(WinError::code::<{error:#x}>())") }
}

/// NULL の出力先の最後のエラーの Rust の式。ERROR_NOACCESS は名前の付いた値だけで書ける。
///
/// # 契約
/// - 後: 998 なら `WinError::NULL_OUTPUT`、他は番号から作る式
fn null_error(error: u32) -> String {
    if error == 998 { "WinError::NULL_OUTPUT".to_owned() } else { format!("WinError::code::<{error:#x}>()") }
}

/// # 契約
/// - 後: 語の並びの Rust の配列の要素 (16 進)
fn hexes(words: &[u32]) -> Vec<String> {
    words.iter().map(|word| format!("{word:#x}")).collect()
}

/// guest/spi.golden から表を作る。
///
/// # 契約
/// - 拒む: 行の書き方の違い、モジュールの説明の確かめに合わない行、欠けた行なら `Err`
/// - 後: `SPI_SIMPLE`・`SPI_FIRST`・`SPI_PARAMS`・`SPI_FLAGS`・`SPI_NULLS` と構造の中身の定数の Rust のソース
pub fn system_parameters(golden: &str, first_goldens: &[(u32, String)]) -> Result<String, String> {
    let mut lines = BTreeMap::new();
    let mut order = Vec::new();
    for text in golden.lines() {
        if !text.contains(" words:") {
            continue;
        }
        let (name, line) = parse(text)?;
        order.push(name.clone());
        if lines.insert(name.clone(), line).is_some() && !name.starts_with("get") {
            return Err(format!("二度ある行: {text}"));
        }
    }
    let mut simple = Vec::new();
    let mut by_action = BTreeMap::new();
    for text in golden.lines() {
        let Some(rest) = text.strip_prefix("get.").or_else(|| text.strip_prefix("unknown.")) else { continue };
        let (_, line) = parse(&format!("x.{rest}"))?;
        if line.error == 0 {
            return Err(format!("最後のエラーを 0 にする get の行 (プロセスで最初の呼び出しは first の行に): {text}"));
        }
        simple.push(format!("Simple {{ action: {:#x}, ok: {}, error: {}, words: &[{}] }}", line.action, line.result != 0, effect(line.error), hexes(&line.words).join(", ")));
        by_action.insert(line.action, line);
    }
    let same = |name: &str, line: &Line| -> Result<(), String> {
        let get = by_action.get(&line.action).ok_or_else(|| format!("{name}: get の行の無い操作 {:#x}", line.action))?;
        if get.result != line.result || get.words != line.words {
            return Err(format!("{name}: get の行と違う結果 {:#x}", line.action));
        }
        Ok(())
    };
    let mut first = Vec::new();
    let mut params = Vec::new();
    let mut flags = Vec::new();
    let mut nulls = Vec::new();
    for (name, line) in &lines {
        match name.as_str() {
            "first" => {
                same(name, line)?;
                if line.error != MARK {
                    return Err(format!("GetSystemMetrics の後の最初の呼び出しが最後のエラーを変える: {:#x}", line.action));
                }
            }
            "param" if line.error == MARK => {
                same(name, line)?;
                params.push(format!("({:#x}, {PARAM_MEASURED})", line.action));
            }
            "flags" if line.error == MARK => {
                let get = by_action.get(&line.action).ok_or_else(|| format!("{name}: get の行の無い操作 {:#x}", line.action))?;
                if get.words != line.words {
                    return Err(format!("{name}: get の行と違う語 {:#x}", line.action));
                }
                flags.push(format!("({:#x}, {FLAGS_MEASURED}, {})", line.action, line.result != 0));
            }
            "null" if line.result == 0 && line.words.is_empty() && line.error != MARK => nulls.push(format!("({:#x}, {})", line.action, null_error(line.error))),
            _ => {}
        }
    }
    for (action, first_golden) in first_goldens {
        match [first_error(first_golden, "spi")?, first_error(first_golden, "metric")?, first_error(first_golden, "nonclient")?, first_error(first_golden, "size")?] {
            [0, MARK, 0, MARK] => first.push(format!("{action:#x}")),
            errors => return Err(format!("SystemParametersInfoA({action:#x}) と GetSystemMetrics が一度だけの準備を共にする形でない: {errors:x?}")),
        }
    }
    let line = |name: &str| lines.get(name).ok_or_else(|| format!("{name} の行が無い"));
    let full = nonclient(&lines, &order)?;
    let font = line("iconfont.60")?;
    if line("iconfont.0")?.words != font.words || font.words.len() != 15 {
        return Err("ICONTITLELOGFONT が uiParam で変わるか LOGFONTA の大きさでない".to_owned());
    }
    let mut out = [
        table("Windows 実機で測った SystemParametersInfoA の単純な操作 (guest/spi.golden から build.rs が作る)。", "const SPI_SIMPLE", "Simple", &simple),
        table("プロセスで最初の呼び出しが最後のエラーを 0 にすることを測った操作。", "const SPI_FIRST", "u32", &first),
        table("0 でない uiParam で測った (操作, uiParam)。", "const SPI_PARAMS", "(u32, u32)", &params),
        table("0 でない fWinIni で測った (操作, fWinIni, TRUE を返すか)。語は get と同じに書き、最後のエラーは変えない。", "const SPI_FLAGS", "(u32, u32, bool)", &flags),
        table("NULL の出力先で測った (操作, 最後のエラー)。", "const SPI_NULLS", "(u32, WinError)", &nulls),
        table("NONCLIENTMETRICSA (344 バイト、cbSize を含む)。", "const NONCLIENT_METRICS", "u32", &hexes(&full.words)),
        table("SPI_GETICONTITLELOGFONT の LOGFONTA。", "const ICON_TITLE_FONT", "u32", &hexes(&font.words)),
    ]
    .concat();
    for (name, constant, size) in [("iconmetrics", "ICON_METRICS", 19), ("minimized", "MINIMIZED_METRICS", 5), ("animation", "ANIMATION_INFO", 2)] {
        let measured = line(name)?;
        if measured.result != 1 || measured.error != MARK || measured.words.len() != size {
            return Err(format!("{name}: 構造の大きさの中身でない"));
        }
        out.push_str(&table(&format!("guest/spi.golden の {name} の行の構造 (cbSize を含む)。"), &format!("const {constant}"), "u32", &hexes(&measured.words)));
    }
    Ok(out)
}

/// NONCLIENTMETRICSA の行を確かめ、344 バイトの中身の行を返す。
///
/// # 契約
/// - 拒む: モジュールの説明の nonclient の行の確かめに合わなければ `Err`
/// - 後: nonclient.344 の行
fn nonclient<'a>(lines: &'a BTreeMap<String, Line>, order: &[String]) -> Result<&'a Line, String> {
    let line = |name: &str| lines.get(name).ok_or_else(|| format!("{name} の行が無い"));
    let full = line("nonclient.344")?;
    let old = line("nonclient.340")?;
    let first_nonclient = order.iter().find(|name| name.starts_with("nonclient.34")).ok_or("NONCLIENTMETRICS の行が無い")?;
    for (name, sized) in [("nonclient.344", full), ("nonclient.340", old)] {
        let expected = if name == first_nonclient { 0 } else { MARK };
        if sized.action != NONCLIENT || sized.result != 1 || sized.error != expected {
            return Err(format!("{name}: 最初の NONCLIENTMETRICS だけが最後のエラーを 0 にする形でない"));
        }
    }
    let (Some((&344, tail)), Some((&340, old_tail))) = (full.words.split_first(), old.words.split_first()) else {
        return Err("NONCLIENTMETRICS の cbSize が 344 と 340 でない".to_owned());
    };
    if tail.len() != 85 || tail.get(..84) != Some(old_tail) {
        return Err("340 の NONCLIENTMETRICS が 344 の中身の最後の語を除いたものでない".to_owned());
    }
    for name in ["nonclient.param100", "nonclient.344.again"] {
        let again = line(name)?;
        if again.result != 1 || again.error != MARK || again.words != full.words {
            return Err(format!("{name}: 344 の NONCLIENTMETRICS と違う"));
        }
    }
    for (name, size) in [("nonclient.size0", Some(0)), ("nonclient.size100", Some(100)), ("nonclient.null", None)] {
        let failed = line(name)?;
        let written = match size {
            Some(size) => vec![size],
            None => Vec::new(),
        };
        if failed.result != 0 || failed.error != MARK || failed.words != written {
            return Err(format!("{name}: 何も書かず最後のエラーを変えない失敗でない"));
        }
    }
    Ok(full)
}

/// guest/dxutwin.golden の `sticky`・`toggle`・`filter` の行から、補助の設定の始めの値の表を作る。`sticky` はプロセスで最初の
/// user32 の関数なので最後のエラーを 0 にし、他は変えない。
///
/// # 契約
/// - 拒む: 行が無いか、答えが TRUE でないか、構造の大きさか最後のエラーが違えば `Err`
/// - 後: 構造の cbSize の後の語の定数と、最初の呼び出しに測った操作の Rust のソース
pub fn access_keys(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (name, constant, doc, count, expected) in [("sticky", "STICKY_KEYS", "STICKYKEYS", 1, 0), ("toggle", "TOGGLE_KEYS", "TOGGLEKEYS", 1, MARK), ("filter", "FILTER_KEYS", "FILTERKEYS", 5, MARK)] {
        let prefix = format!("{name}=0x00000001 error=");
        let line = golden.lines().find_map(|line| line.strip_prefix(prefix.as_str())).ok_or_else(|| format!("{name} の行が無いか TRUE でない"))?;
        let (error, words) = line.split_once(" words=").ok_or_else(|| format!("words の無い行: {line}"))?;
        let words = words.split(',').map(hex).collect::<Result<Vec<u32>, String>>()?;
        let size = words.first().copied().unwrap_or(0);
        if hex(error)? != expected || usize::try_from(size).ok() != Some(usize::saturating_add(count, 1).saturating_mul(4)) {
            return Err(format!("{name} の最後のエラーか構造の大きさが違う: {line}"));
        }
        let values = words.get(1..usize::saturating_add(count, 1)).ok_or_else(|| format!("{name} の語が足りない"))?;
        out.push_str(&table(&format!("始めの {doc} の cbSize の後の語 (guest/dxutwin.golden から build.rs が作る)。"), &format!("const {constant}"), "u32", &hexes(values)));
    }
    out.push_str(&table("プロセスで最初の呼び出しが最後のエラーを 0 にすることを測った操作 (SPI_GETSTICKYKEYS)。", "pub(super) const FIRST", "u32", &["0x3a".to_owned()]));
    Ok(out)
}
