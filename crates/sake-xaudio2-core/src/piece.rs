//! 効果に一拍の音を通す時の、作業場の中身。作業場は入力の XAPO_PROCESS_BUFFER_PARAMETERS、出力のもの、標本の順。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::engine::Engine;
use crate::rack::Job;
use crate::xapo::{Block, bytes_for, bytes_of, frames_in, samples_of};

/// 出力の XAPO_PROCESS_BUFFER_PARAMETERS の位置。
const PIECE_OUT: u32 = 12;
/// 標本の始まりの位置。
const SAMPLES_AT: u32 = 24;

/// 作業場の大きさ。
///
/// # 契約
/// - 後: 二つの記述と標本の大きさ @test(prop_a_piece_is_written_and_read)
#[must_use]
pub fn size_of(job: &Job) -> u32 {
    Block(bytes_for(job.samples.len())).at(SAMPLES_AT)
}

/// 頼みの標本の数 (チャンネルごと)。声が無ければ `None`。
///
/// # 契約
/// - 後: 標本の数を声のチャンネルの数で割る @test(prop_a_piece_is_written_and_read)
#[must_use]
pub fn frames_of(engine: &Engine, job: &Job) -> Option<u32> {
    engine.voice(job.voice).map(|found| frames_in(job.samples.len(), found.channels()))
}

/// 作業場 `block` に入力を書き、IXAPOProcess::Process の引数を返す。
///
/// # 契約
/// - 後: 入力と出力の記述は同じ場所を指し、無音でなければ旗は 1 @test(prop_a_piece_is_written_and_read)
///
/// # Errors
///
/// 書けない作業場は [`Halt::Fault`]。
pub fn write(mut guest: Guest<'_>, block: Block, job: &Job, frames: u32) -> Result<[u32; 5], Halt> {
    let flags = u32::from(!job.silent);
    let data = block.at(SAMPLES_AT);
    for at in [0, PIECE_OUT] {
        guest.write_words(Va::new(block.at(at)), &[data, flags, frames])?;
    }
    guest.write(Va::new(data), &bytes_of(&job.samples))?;
    Ok([1, block.at(0), 1, block.at(PIECE_OUT), u32::from(job.enabled)])
}

/// Process が書いた出力の記述の標本の数と、無音かと、`count` 個の標本。無音ならメモリは読まない。
///
/// # 契約
/// - 後: 無音なら 0 の列 @test(prop_a_piece_is_written_and_read)
///
/// # Errors
///
/// 読めない作業場は [`Halt::Fault`]。
pub fn read(mut guest: Guest<'_>, block: Block, count: usize) -> Result<(u32, bool, Vec<f32>), Halt> {
    let [_, flags, frames] = guest.words::<3>(Va::new(block.at(PIECE_OUT)))?;
    let silent = flags == 0;
    let samples = if silent {
        vec![0.0; count]
    } else {
        let len = usize::try_from(bytes_for(count)).map_err(|_| Halt::Refused(crate::building::BuildCase::EffectChain.into()))?;
        samples_of(&guest.read_vec(Va::new(block.at(SAMPLES_AT)), len)?)
    };
    Ok((frames, silent, samples))
}

#[cfg(test)]
mod tests;
