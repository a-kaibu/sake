//! HGLOBAL の上の流れの状態。動きは `sake-ole32` の `flow` と `stream`、計算は `sake-ole32-core` の `hstream`。

pub use sake_ole32_core::flow::Spot;
pub use sake_ole32_core::hstream::table::{Shared, Streams, View};
