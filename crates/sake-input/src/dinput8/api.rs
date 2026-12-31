//! dinput8 の関数の表 (`DirectInput8Create`)。
//!
//! 処理は `sake-dinput-core` の `handlers` にある。

use sake::win::api::{Api, api};
use sake_dinput_core::handlers::factory;

use super::desk::{UserDesks, view};

/// 実装している dinput8 の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput8, "DirectInput8Create", narrow step(view) factory::Create<UserDesks, factory::DirectInput8Create>, loads Unmeasured),
];
