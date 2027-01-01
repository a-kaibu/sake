//! MCI の WAVE の装置の計算: PCM の形式 ([`pcm`])、ファイルの中身 ([`clip`])、再生の状態の移り方 ([`play`])、状態の答え
//! ([`status`])、waveOut の出力装置の列 ([`queue`])。

pub mod cases;
pub mod clip;
pub mod control;
pub mod deck;
pub mod decks;
pub mod effects;
pub mod header;
pub mod headers;
pub mod layout;
pub mod open;
pub mod opened;
pub mod pcm;
pub mod play;
pub mod run;
pub mod position;
pub mod queue;
#[cfg(kani)]
mod proofs;
pub mod status;
pub mod transport;
#[cfg(test)]
mod tests;
