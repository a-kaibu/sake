//! 番地ごとの、待つスレッドの列のうち、待ちが解けたときと、列の他で待つスレッドも使う部分。列に加わる・眠る・起こす口は `sake_kernel32::park`。

use kome::{ObjectId, ThreadId};


/// 番地ごとの列と、スレッドごとの起こす合図。
pub type Parking = sake_kernel32_core::wait::parking::Parking<ThreadId, ObjectId>;

