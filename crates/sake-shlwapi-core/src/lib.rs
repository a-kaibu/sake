//! shlwapi の計算。ゲストのメモリも実行の文脈も知らない。

pub mod autocomplete;
pub mod cases;
pub mod color;
pub mod family;
pub mod fdsa;
pub mod find;
pub mod identity;
pub mod memstream;
pub mod path;
pub mod search;
pub mod spec;
pub mod url;
pub mod view;

#[cfg(test)]
mod testing;
