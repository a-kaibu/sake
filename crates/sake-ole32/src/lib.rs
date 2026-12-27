//! 葉の DLL の ole32: COM の初期化、クラスのオブジェクト、流れ、エラーの情報、WMI。状態は持たず、土台の持つ ole32 の状態 ([`sake::win::ole32::Ole32`]) を文脈から借りる。
//!
//! COM のオブジェクトの作り方と状態の型は `sake::win::ole32` にある。依存の向きは、ここから土台への一方だけ。

#[cfg(flux)]
extern crate flux_core;

mod activate;
mod classobj;
mod clsid;
pub mod coinit;
pub mod errinfo;
pub mod flow;
mod guidtext;
pub mod malloc;
mod needs;
mod propvariant;
mod security;
pub mod stream;
mod marshal;
mod taskbar;
mod wmi;

#[cfg(kani)]
mod proofs;

use sake::win::leaf::{Hooks, OleSteps};

/// 土台が受けた、オブジェクトの関数の戻りの続き。
const HOOKS: Hooks = Hooks { ole: Some(OleSteps { error_info: errinfo::returned, class_object: classobj::returned, marshal: marshal::returned }), ..Hooks::NONE };

sake::win::leaf::leaf!(Ole32, interfaces INTERFACES, hooks HOOKS);

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
static INTERFACES: &[&sake::win::ole32::com::Interface] = &[
    &malloc::IMALLOC,
    &stream::ISTREAM,
    &taskbar::ITASKBARLIST4,
    &wmi::vtables::IWBEMLOCATOR,
    &wmi::vtables::IWBEMSERVICES,
    &wmi::vtables::IENUMWBEMCLASSOBJECT,
    &wmi::vtables::IWBEMCLASSOBJECT,
];

/// この crate の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &activate::APIS,
    &classobj::APIS,
    &clsid::APIS,
    &coinit::APIS,
    &errinfo::APIS,
    &guidtext::APIS,
    &malloc::APIS,
    &marshal::APIS,
    &propvariant::APIS,
    &security::APIS,
    &stream::APIS,
];
