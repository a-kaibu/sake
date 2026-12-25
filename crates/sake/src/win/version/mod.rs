//! version の関数と、その状態。

pub mod cases;
mod fileversion;
mod needs;
mod otherfile;

use crate::win::ctx::DllState as _;
use crate::win::leaf::{Reads, enter};
use crate::win::state;

/// 読み込み中のファイルの版の情報の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VersionRead {
    /// 関数の名前。
    api: &'static str,
    /// 問い合わせ。
    query: fileversion::Query,
}

/// version の状態。
#[derive(Debug, Default)]
pub struct Version {
    /// 版の情報を読んでいるファイルの問い合わせ (要求の番号ごと)。
    reads: std::collections::BTreeMap<kome::IoId, VersionRead>,
}

crate::win::leaf::leaf!(Version, Version, reads READS);

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| otherfile::settled(&mut enter(loans, process, at)?, finished),
    forget: |loans, process, io| {
        let (version, _) = Version::lend(loans, process).ok_or(state("version の状態"))?;
        version.reads.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。win/version/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &fileversion::APIS,
];

impl crate::win::ctx::SetsLastError for Version {}
