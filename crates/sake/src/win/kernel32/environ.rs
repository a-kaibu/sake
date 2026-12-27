//! 環境変数の並びと展開。規則は `sake_kernel32_core::environ` にある。

pub use sake_kernel32_core::environ::{Environment, Form, Placed, Text, expand};
