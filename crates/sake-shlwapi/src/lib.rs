//! shlwapi (シェルの軽い道具) の関数。状態はパスの関数と IsOS の初めの呼び出しと、SHAllocShared のブロックと、SHCreateMemStream の流れだけ。

use sake_user32::desk::Desk;
use sake_save::Save;

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
mod autocomplete;
mod blocks;
mod color;
mod fdsa;
mod find;
mod heap;
pub mod held;
mod identity;
mod memstream;
mod path;
mod needs;
mod search;
mod spec;
mod url;

/// shlwapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Shlwapi {
    /// IsOS に問うた、一度だけの準備をする種類。
    asked: sake_shlwapi_core::identity::Asked,
    /// SHAllocShared のハンドルと、ブロックの持ち主。
    shared: sake_ordered::BTreeMap<u32, sake_shlwapi_core::blocks::calls::Owner>,
    /// SHCreateMemStream の流れ。
    memory: sake_shlwapi_core::memstream::streams::MemStreams,
}

sake::win::leaf::leaf!(Shlwapi, Shlwapi, over Desk, interfaces &memstream::INTERFACES);

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &autocomplete::APIS,
    &blocks::APIS,
    &color::APIS,
    &fdsa::APIS,
    &find::APIS,
    &identity::APIS,
    &memstream::APIS,
    &path::APIS,
    &search::APIS,
    &spec::APIS,
    &url::APIS,
];

impl sake::win::ctx::SetsLastError for Shlwapi {}
