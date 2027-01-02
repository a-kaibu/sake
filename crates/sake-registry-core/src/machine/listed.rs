//! Software\\Classes の子の名前の表 (CI の Windows 実機で列挙した名前を大文字にして並べたもの)。

#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use crate::tree::Listed;

/// 表の行を、引きやすい順の並びにする。
fn rows(table: &'static str) -> Vec<Vec<u16>> {
    let mut rows: Vec<Vec<u16>> = table.lines().map(|line| line.encode_utf16().collect()).collect();
    rows.sort_unstable();
    rows
}

static USER: LazyLock<Vec<Vec<u16>>> = LazyLock::new(|| rows(include_str!("classes_user.txt")));
static MACHINE: LazyLock<Vec<Vec<u16>>> = LazyLock::new(|| rows(include_str!("classes_machine.txt")));

impl Listed {
    /// 表に、大文字にした名前 `name` があるか。
    ///
    /// # 契約
    /// - 後: 表のどれかの行と同じ名前なら `true` @test(every_listed_name_is_held)
    pub(crate) fn holds(self, name: &[u16]) -> bool {
        let table = match self {
            Listed::UserClasses => &USER,
            Listed::MachineClasses => &MACHINE,
        };
        table.binary_search_by(|row| row.as_slice().cmp(name)).is_ok()
    }
}
