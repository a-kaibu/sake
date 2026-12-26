//! x64 から呼べる関数の表 (`apis.tsv`) の行を読む計算。
//!
//! 一行は、DLL、名前、出力の構造体を書いたと分かる答え、32 ビットの関数が x64 の形のまま扱う引数の番号の、タブで区切った四列。

use crate::call::Written;
use crate::types::{self, Function, Kind, Value};

/// 一行の読み取り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'t> {
    /// DLL (小文字、拡張子なし)。
    pub module: &'t str,
    /// 名前。
    pub name: &'t str,
    /// 引数と答えの形。x64 の形のまま渡す引数は、ただの番地にしてある。
    pub function: Function,
    /// 出力の構造体を書いたと分かる答え。
    pub written: Written,
}

/// 引数の番号の並び `text` (`-` は無し)。
///
/// # 契約
/// - 拒む: 数でない番号があれば `None` @test(sake-win64::listing tests::broken_rows_are_refused)
/// - 後: 番号 @test(sake-win64::listing tests::a_row_reads_back)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
fn listed(text: &str) -> Option<Vec<usize>> {
    if text == "-" { Some(Vec::new()) } else { text.split(',').map(|at| at.parse().ok()).collect() }
}

/// 表の一行 `line`。
///
/// # 契約
/// - 拒む: 列の足りないか多い行、知らない答えの列、型の表に無い関数、引数の数を超える番号なら `None` @test(sake-win64::listing tests::broken_rows_are_refused)
/// - 後: その行の関数。番号の引数だけをただの番地にする @test(sake-win64::listing tests::a_row_reads_back)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
#[must_use]
pub fn row(line: &str) -> Option<Row<'_>> {
    let mut columns = line.split('\t');
    let (module, name) = (columns.next()?, columns.next()?);
    let written = match columns.next()? {
        "-" => Written::Nothing,
        "always" => Written::Always,
        "nonzero" => Written::NonZero,
        "zero" => Written::Zero,
        "notminusone" => Written::NotMinusOne,
        _ => return None,
    };
    // 型の表 (win32metadata) は、kernel.appcore の関数を kernel32 に載せる。
    let typed = if module == "kernel.appcore" { "kernel32" } else { module };
    // 型の表は、kernel32 の ANSI 版の GetEnvironmentStringsA を、もう一つの書き出し名 GetEnvironmentStrings で載せる。
    let signature = if name == "GetEnvironmentStringsA" { "GetEnvironmentStrings" } else { name };
    let mut function = types::function(typed, signature)?;
    for at in listed(columns.next()?)? {
        *function.params.get_mut(at)? = Value::Plain(Kind::Pointer);
    }
    if columns.next().is_some() {
        return None;
    }
    Some(Row { module, name, function, written })
}
