//! advapi32 の関数と、その状態。

pub(super) mod registry;

/// advapi32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Advapi32 {
    /// レジストリ。
    pub(in crate::win) registry: registry::Registry,
}
