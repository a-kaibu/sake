//! DirectInput の 7 までの版: dinput.dll の `DirectInputCreateA` と、IDirectInput・IDirectInputDevice の表。
//!
//! 三つの版のインターフェイス (IDirectInput・IDirectInput2・IDirectInput7) は一つのポインタで、表は最も新しい版の並び
//! (Windows 実機 guest/dinput5.golden の *.query.2a・*.query.7a)。状態と方法は DirectInput 8 ([`super::dinput8`]) と同じ。

pub mod api;
pub mod vtables;

sake::win::leaf::leaf!(Dinput, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。src/dinput/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];
