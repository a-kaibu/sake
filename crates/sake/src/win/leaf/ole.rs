//! ole32 の葉の続き。

use super::*;
use crate::win::ole32::{Ole32, classobj, errinfo, marshal};

/// ole32 の呼んだオブジェクトの関数が戻った後の続き。
#[derive(Clone, Copy, Debug)]
pub struct OleSteps {
    /// SetErrorInfo・GetErrorInfo の続き。
    pub error_info: fn(&mut Ctx<'_, '_, Ole32>, errinfo::Step, u32) -> Result<Reply, End>,
    /// クラスのオブジェクトの続き。
    pub class_object: fn(&mut Ctx<'_, '_, Ole32>, classobj::Step, u32, &[Vec<u8>]) -> Result<Reply, End>,
    /// インターフェイスの受け渡しの続き。
    pub marshal: fn(&mut Ctx<'_, '_, Ole32>, marshal::Step, u32, &[Vec<u8>]) -> Result<Reply, End>,
}
