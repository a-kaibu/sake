//! 単体試験の一覧。feature `unit` のときだけある。
//!
//! 試験の実行ファイル (`--test`) は crate の全てをもう一度コンパイルするので、変えた所だけの試験では、試験をこのライブラリの中に作って
//! crate `sake-unit` が走らせる (scripts/ci/test.sh)。毎朝の run は、ふつうの試験の実行ファイルで全てを走らせる。

/// 一つの単体試験。
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    /// 試験のあるモジュール (`sake::` から始まる)。
    pub module: &'static str,
    /// 試験の関数の名前。
    pub name: &'static str,
    /// 試験を走らせ、通ったかを返す。
    pub run: fn() -> bool,
}

/// この crate の全ての単体試験。`sake_unit_macros` の `#[test]` が、リンクのときに集まる形で足す。
#[linkme::distributed_slice]
pub static UNITS: [Unit];
