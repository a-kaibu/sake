//! 型情報から計算した構造体の並びを、mingw-w64 のヘッダを clang に翻訳させた並びと照らす。
//!
//! mingw-w64 のヘッダは win32metadata と別に書かれたものなので、同じ誤りを共に持たない。ヘッダに無い名前と、理由の分かっている違いは
//! headers-known.txt に並べる。そこに無い違いがあるか、並べたものが合うようになれば失敗する。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use sake_guestbuild::tool::write;

const TARGETS: [&str; 2] = ["i686-w64-mingw32", "x86_64-w64-mingw32"];
const HEADERS: &str = "winsock2 ws2tcpip mswsock windows windowsx commctrl commdlg shellapi shlobj shlwapi mmsystem mmreg msacm vfw objbase oleauto imm usp10 psapi winhttp hidsdi xinput d3d9 ddraw dinput dsound wtsapi32 uxtheme winnetwk tlhelp32 wincrypt aclapi sddl olectl wbemcli evntrace evntcons wincred ntsecapi";
/// `winhttp.h` と定義が重なって同じ翻訳に取り込めないヘッダ。`winhttp` をこれに替えた組でも翻訳し、どちらかで合えば合うとする。
const INSTEAD_OF_WINHTTP: &str = "wininet";
const SETTINGS: &str = r"#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#define DIRECTINPUT_VERSION 0x800
#include <stddef.h>
";
const MACROS: &str = r#"#define BY(narrow, wide) (sizeof(void *) == 8 ? (wide) : (narrow))
#define SIZE(type, narrow, wide) _Static_assert(sizeof(type) == BY(narrow, wide), "layout");
#define AT(type, member, narrow, wide) _Static_assert(offsetof(type, member) == BY(narrow, wide), "layout");
"#;
/// 照らし方が誤りを見つけることを、毎回この誤った行で確かめる。
const WRONG: [&str; 2] = ["SIZE(POINT, 9, 9)", "AT(POINT, y, 5, 5)"];
const KNOWN: &str = include_str!("../headers-known.txt");

/// ヘッダとの違い方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Difference {
    /// ヘッダに無い名前。
    Absent,
    /// 並びが違う。
    Differs,
}

/// `target` の `headers` と合わない `checks` の行。
fn differing<'a>(checks: &[&'a str], target: &str, headers: &str, place: &Path) -> Result<BTreeMap<&'a str, Difference>, String> {
    let includes: Vec<String> = headers.split(' ').map(|name| format!("#include <{name}.h>\n")).collect();
    let head = [SETTINGS, &includes.concat(), MACROS].concat();
    let source = place.join(format!("{target}.c"));
    write(&source, &format!("{head}{}\n", checks.join("\n")))?;
    let mut clang = Command::new(sake_guestbuild::tool("clang"));
    clang.args([&format!("--target={target}"), "-fsyntax-only", "-ferror-limit=0", "-w", &format!("-I/usr/{target}/include")]).arg(&source);
    let said = clang.output().map_err(|error| format!("clang: {error}"))?.stderr;
    let mut found = BTreeMap::new();
    let own = format!("{}:", source.display());
    for line in String::from_utf8_lossy(&said).lines() {
        let Some((place, why)) = line.split_once(" error: ") else { continue };
        let at = place.strip_prefix(&own).and_then(|rest| rest.split(':').next()?.parse::<usize>().ok()?.checked_sub(head.lines().count() + 1));
        let check = at.and_then(|at| checks.get(at)).ok_or_else(|| format!("ヘッダを翻訳できない: {line}"))?;
        let kind = if why.contains("static assertion failed") { Difference::Differs } else { Difference::Absent };
        let kept = found.entry(*check).or_insert(kind);
        *kept = kind.max(*kept);
    }
    Ok(found)
}

/// 行 `SIZE(型, ..)` か `AT(型, 欄, ..)` の名前 (`型` か `型.欄`)。
fn name(check: &str) -> Option<String> {
    let (kind, rest) = check.split_once('(')?;
    let mut names = rest.split(", ");
    let ty = names.next()?;
    Some(if kind == "AT" { format!("{ty}.{}", names.next()?) } else { ty.to_owned() })
}

/// `checks` の全ての行を照らす。違いが headers-known.txt と同じなら真。
pub fn compared(checks: &str, place: &Path) -> Result<bool, String> {
    let checks: Vec<&str> = checks.lines().chain(WRONG).collect();
    let mut lines = BTreeSet::new();
    let sets = [HEADERS.to_owned(), HEADERS.replace("winhttp", INSTEAD_OF_WINHTTP)];
    for target in TARGETS {
        let mut found: Option<BTreeMap<&str, Difference>> = None;
        for headers in &sets {
            let one = differing(&checks, target, headers, place)?;
            if WRONG.iter().any(|wrong| one.get(wrong) != Some(&Difference::Differs)) {
                return Err("誤った並びを見つけられない".to_owned());
            }
            // どの組でも合わない行だけを残し、違い方は近い方 (名前がある方) を取る。
            found = Some(match found {
                None => one,
                Some(kept) => kept.into_iter().filter_map(|(check, kind)| one.get(check).map(|&other| (check, kind.min(other)))).collect(),
            });
        }
        let found = found.unwrap_or_default();
        for (check, kind) in found.iter().filter(|(check, _)| !WRONG.contains(check)) {
            lines.insert((*kind, name(check).ok_or_else(|| format!("読めない行 {check}"))?));
        }
    }
    // 型ごと無ければ、欄の行は要らない。
    let whole: BTreeSet<_> = lines.iter().filter(|line| !line.1.contains('.')).cloned().collect();
    lines.retain(|(_, name)| name.split_once('.').is_none_or(|(ty, _)| !whole.contains(&(Difference::Absent, ty.to_owned()))));
    let lines: BTreeSet<String> = lines.into_iter().map(|(kind, name)| format!("{} {name}", if kind == Difference::Absent { "absent" } else { "differs" })).collect();
    let known: BTreeSet<String> = KNOWN.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).map(|line| line.split_whitespace().take(2).collect::<Vec<_>>().join(" ")).collect();
    lines.difference(&known).for_each(|line| println!("新しい違い: {line}"));
    known.difference(&lines).for_each(|line| println!("もう違わない (headers-known.txt から消す): {line}"));
    println!("{} 行のうち、違いと無い名前は {} 件", checks.len() - WRONG.len(), lines.len());
    Ok(lines == known)
}
