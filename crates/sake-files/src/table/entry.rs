//! 記述子一つの指すもの。

use sake_num::{Absent, OrAbsent as _};

use super::{Description, Descriptors, Table};
use crate::{Answer, Failure};

impl Table {
    /// `held` の表 (無ければ今のプロセスの表) の記述子 `fd` の、開いたものと、その番号と、exec で閉じる印。開いていなければ `None`。
    pub(crate) fn entry(&self, held: Option<&Descriptors>, fd: i32) -> Answer<Option<(Description, u64, bool)>> {
        let held = held.absent(Absent::Omitted, &self.descriptors);
        let Some(descriptor) = held.0.get(&fd) else { return Ok(None) };
        let description = self.descriptions.get(&descriptor.description).copied().ok_or(Failure::Broken("記述子の指すものが無い"))?;
        Ok(Some((description, descriptor.description, descriptor.close_on_exec)))
    }
}
