//! 幅を変えて呼べることを確かめた関数の表 (`apis.tsv`)。
//!
//! 引数と答えの形は型の表 ([`sake_win64::types`]) にあるが、型からは決まらないこと (失敗したときに出力の構造体を書くか、戻った後も
//! 構造体を使うか、幅で変わる振る舞いが無いか) は関数ごとに確かめる。表に無い関数は、32 ビットの実装があっても呼ばない。

use sake_win64::types::{self, Function};

/// 表。列は DLL、名前、出力の構造体を書いたと分かる答え、戻った後も使われるので 0 だけを受け取る引数。
const TABLE: &str = include_str!("apis.tsv");

/// 出力の構造体を書いたと分かる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Written {
    /// 出力の構造体は無い。
    Nothing,
    /// いつも書く。
    Always,
    /// 答えが 0 でないとき。
    NonZero,
    /// 答えが 0 のとき。
    Zero,
}

/// x64 から呼べる関数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Wide {
    /// DLL (小文字、拡張子なし)。
    pub(super) module: &'static str,
    /// 名前。
    pub(super) name: &'static str,
    /// 引数と答えの形。
    pub(super) function: Function,
    /// 出力の構造体を書いたと分かる答え。
    pub(super) written: Written,
    /// 0 だけを受け取る引数。
    pub(super) kept: Vec<usize>,
}

/// 表の一行。
///
/// # 契約
/// - 拒む: 列の足りない行か、型の表に無い関数なら `None` @test(every_row_is_whole)
/// - 後: その行の関数 @test(every_row_is_whole)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
#[flux_rs::spec(fn(&str) -> Option<Wide>)]
fn row(line: &'static str) -> Option<Wide> {
    let mut columns = line.split('\t');
    let (module, name) = (columns.next()?, columns.next()?);
    let written = match columns.next()? {
        "-" => Written::Nothing,
        "always" => Written::Always,
        "nonzero" => Written::NonZero,
        "zero" => Written::Zero,
        _ => return None,
    };
    let kept = columns.next()?;
    let kept = if kept == "-" { Vec::new() } else { kept.split(',').map(|at| at.parse().ok()).collect::<Option<Vec<usize>>>()? };
    Some(Wide { module, name, function: types::function(module, name)?, written, kept })
}

impl Wide {
    /// DLL `module` の関数 `name`。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `None` @test(sake::win64 what_is_not_listed_is_named)
    /// - 後: 表の行の関数 @test(sake::win64 every_listed_function_is_called)
    ///
    /// 篩型で絞らない: 名前はどれでも (表と比べるだけ)
    #[flux_rs::spec(fn(&str, &str) -> Option<Wide>)]
    pub(super) fn find(module: &str, name: &str) -> Option<Wide> {
        let module = module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").unwrap_or(&module);
        let wanted = format!("{module}\t{name}\t");
        TABLE.lines().find(|line| line.starts_with(&wanted)).and_then(row)
    }
}
