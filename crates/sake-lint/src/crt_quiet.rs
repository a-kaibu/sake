//! ゲストの C のランタイムが、デバッガへ知らせずに errno を引数の誤り (EINVAL・EBADF) にする所。
//!
//! Windows の msvcrt は、ほとんどの引数の誤りで OutputDebugStringA を呼んでから戻る (guest/crtbad.golden の `debug:`)。C では
//! `refuse`・`invalid_parameter` がそれを行う。`set_errno` で番号だけを置くと、プログラムのハンドラが見る例外が一つ足りなくなる。
//! 知らせない所は関数ごとに、そう測った行か、引数の誤りでない訳をここに並べる。

use crate::{Kind, Repo, Report, Rule};

/// C のランタイムの置き場。
const DIR: &str = "guest/crt/msvcrt/";
/// この規則のソース (知らせない所の表)。
const HERE: &str = "crates/sake-lint/src/crt_quiet.rs";

/// 知らせない訳。
enum Why {
    /// Windows 実機の出力の行 (`debug:` が無く、errno が変わる)。
    Measured(&'static str),
    /// 引数の誤りでなく、OS の失敗を写す。
    OsFailure,
}

/// 知らせずに EINVAL か EBADF を置く関数。
const QUIET: [(&str, &str, Why); 10] = [
    ("lowio.c", "map_os_error", Why::OsFailure),
    ("lowio.c", "transfer_error", Why::OsFailure),
    ("lowio.c", "commit_fd", Why::OsFailure),
    ("signal.c", "signal", Why::OsFailure),
    ("mbctype.c", "_setmbcp", Why::Measured("crtbad.golden: setmbcp_odd")),
    ("stdio.c", "fopen", Why::Measured("crtbad.golden: fopen_name")),
    ("stdio.c", "fseek", Why::Measured("crtbad.golden: fseek_free")),
    ("stream.c", "_flsbuf", Why::Measured("crtbad.golden: fputc_free, fputc_read")),
    ("stream.c", "tell_stream", Why::Measured("crtopened.golden: bare")),
    ("time.c", "gmtime", Why::Measured("crtbad.golden: gmtime_low")),
];

/// 関数の定義の頭の行なら、その名前。
fn defined(line: &str) -> Option<&str> {
    if line.starts_with([' ', '#', '/', '}']) || !line.ends_with('{') {
        return None;
    }
    line.split_once('(')?.0.rsplit([' ', '*']).next()
}

/// 引数の誤りの番号だけを置く行か。
fn quiet(line: &str) -> bool {
    line.split_once("set_errno(").is_some_and(|(_, rest)| rest.contains("EINVAL") || rest.contains("EBADF"))
}

/// 番号だけを置く所は [`QUIET`] の関数だけで、表には使わない行が無く、測った行は実機の出力にある。
fn check(repo: &Repo, report: &mut Report) {
    let mut used = [false; QUIET.len()];
    for (path, text) in repo.under(DIR, ".c").chain(repo.under(DIR, ".h")) {
        let file = path.strip_prefix(DIR).unwrap_or(path);
        let mut function = "";
        for (at, line) in text.lines().enumerate() {
            function = defined(line).unwrap_or(function);
            if !quiet(line) {
                continue;
            }
            match QUIET.iter().zip(&mut used).find(|((of, name, _), _)| *of == file && *name == function) {
                Some((_, used)) => *used = true,
                None => report.add(path, at.saturating_add(1), format!("{function} がデバッガへ知らせずに引数の誤りの番号を置く (refuse か invalid_parameter を呼ぶ。知らせないと測ったら {HERE} の QUIET に行を足す)")),
            }
        }
    }
    for ((file, function, why), used) in QUIET.iter().zip(used) {
        if !used {
            report.add(HERE, 1, format!("QUIET の {file} の {function} は引数の誤りの番号を置かない"));
        }
        if let Why::Measured(rows) = why {
            crate::verified::item(repo, report, HERE, 1, rows);
        }
    }
}

/// 自己試験: 新しい関数が番号だけを置いて戻る。
fn silent(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/stdio.c", |text| text.replacen("int _fileno(FILE *stream) {\n    if (stream == NULL) {\n        invalid_parameter();", "int _fileno(FILE *stream) {\n    if (stream == NULL) {\n        set_errno(EINVAL);", 1));
}

/// 自己試験: ひな型の中で番号だけを置く。
fn silent_template(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/print.h", |text| text.replacen("invalid_parameter();", "set_errno(EINVAL);", 1));
}

/// 自己試験: 知らせるようにした関数が表に残る。
fn stale(repo: &mut Repo) {
    repo.edit("guest/crt/msvcrt/time.c", |text| text.replace("set_errno(EINVAL)", "refuse(EINVAL)"));
}

/// 自己試験: 測った行の名前が変わった。
fn renamed(repo: &mut Repo) {
    repo.edit("guest/crtbad.golden", |text| text.replace("setmbcp_odd=", "setmbcp_far="));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "crt-quiet-errno",
    kind: Kind::Structure,
    about: "ゲストの C のランタイムは、引数の誤りの errno (EINVAL・EBADF) を、デバッガへ知らせる refuse・invalid_parameter で置く。知らせずに置くのは、Windows でそう測った関数と OS の失敗を写す関数だけ",
    check,
    breaks: &[silent, silent_template, stale, renamed],
};
