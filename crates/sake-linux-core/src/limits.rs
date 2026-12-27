//! カーネルの決まった上限。

/// 一つのプロセスの持てる補助のグループの数の上限 (NGROUPS_MAX)。
pub const SUPPLEMENTARY_GROUPS_MAX: u32 = 65536;
