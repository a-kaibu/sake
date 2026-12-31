//! dinput8 の関数の表 (`DirectInput8Create`) と、core の形にしていない方法が借りる値。
//!
//! 装置の取得の規則は [`super::device`]、参照の数とポインタは [`super::object`] にあり、ここはゲストのメモリと最後のエラーを扱う。

mod lookup;
pub(crate) use self::lookup::{device, edition, front, core_api, same_face, refused};

use sake::win::api::{Api, api};
use sake_dinput_core::handlers::factory;

use super::desk::{UserDesks, view};

/// 実装している dinput8 の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput8, "DirectInput8Create", narrow step(view) factory::Create<UserDesks, factory::DirectInput8Create>, loads Unmeasured),
];
