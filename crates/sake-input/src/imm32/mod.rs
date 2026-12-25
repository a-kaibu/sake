//! imm32 (IME の入力文脈) の関数と、その状態。

pub mod cases;
mod context;
mod needs;
mod status;

use sake::win::user32::desk::Desk;
use sake_save::Save;
use std::collections::BTreeMap;

use kome::ThreadId;

/// imm32 の状態。
#[derive(Debug, Default, Save)]
pub struct Imm32 {
    /// スレッドごとの既定の入力文脈 (最初に要ったときに作る)。
    #[save(1)]
    defaults: BTreeMap<ThreadId, u32>,
    /// 次に作る既定の入力文脈の番号から [`context::FIRST_CONTEXT`] を引いた数。
    #[save(2)]
    made: u32,
    /// 入力文脈ごとの、書いた状態。無ければ [`status::Status::initial`]。
    #[save(3)]
    statuses: BTreeMap<u32, status::Status>,
}

sake::win::leaf::leaf!(Imm32, Imm32, over Desk);

/// この DLL の関数の表。src/imm32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 2] = [
    &context::APIS,
    &status::APIS,
];

impl sake::win::ctx::SetsLastError for Imm32 {}
