//! スレッドのメッセージの列。列そのものは [`sake_user32_core::queue`] にあり、ここは送られた処理の段とフォーカスの型を決める。

pub use sake_user32_core::queue::{KeyboardFocus, Last};

use super::seq;

/// このホストのスレッドのメッセージの列。
pub type Queue = sake_user32_core::queue::Queue<seq::Step, seq::Focus>;
/// このホストのスレッドごとの列。
pub type Queues = sake_user32_core::queue::Queues<seq::Step, seq::Focus>;

// スレッドの列はまとめて確保される (空きの分も)。一部のスレッドだけが持つものは User の表に置く。
const _: () = assert!(size_of::<Queue>() <= 488);
