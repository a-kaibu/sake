//! 番号の順の比べ方の関数の表 ([`sake_kernel32_core::compare::ordinal`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::compare::ordinal;

use crate::memory_of as memory;

/// 番号の順に比べる関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "CompareStringOrdinal", pure(memory) ordinal::compare_string_ordinal)];
