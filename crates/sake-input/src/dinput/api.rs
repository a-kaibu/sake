//! dinput の関数の表 (`DirectInputCreateA`・`DirectInputCreateEx`)。

use sake::win::api::{Api, api};
use sake_dinput_core::handlers::factory;

use crate::dinput8::desk::{UserDesks, view};

/// 実装している dinput の関数。
pub static APIS: [Api; 2] = [
    api!(Dinput, "DirectInputCreateA", narrow step(view) factory::Create<UserDesks, factory::DirectInputCreateA>),
    api!(Dinput, "DirectInputCreateEx", narrow step(view) factory::Create<UserDesks, factory::DirectInputCreateEx>),
];
