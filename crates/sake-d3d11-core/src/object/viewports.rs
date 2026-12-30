//! 描く範囲 (ビューポート) と切り抜きの矩形を決め、尋ねる方法。
//!
//! 実機 (guest/d3d11use.golden・d3d11swap.golden・d3d10pipe.golden)。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::context::Contexts;
use super::lookup::{context, missing, pipeline, pipeline_mut};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::raster::{from_ten, scissor, to_ten, viewport};

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// 描く範囲の口の数 (D3D11_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE)。
const MOST: u32 = 16;

impl Contexts<'_> {
    /// `at` から `count` 個の、`N` 語の並びを読む。
    fn list<const N: usize>(&mut self, count: u32, at: Va) -> Result<Vec<[u32; N]>, Halt> {
        if count > MOST {
            return Err(Halt::Refused(D3d11CoreCase::ViewportCount.into()));
        }
        let stride = u32::try_from(size_of::<[u32; N]>()).map_err(|_| missing("描く範囲の大きさ"))?;
        let mut all = Vec::new();
        for index in 0..count {
            let place = Table { base: at.get(), stride }.at(index).ok_or(Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
            all.push(self.guest.words::<N>(Va::new(place))?);
        }
        Ok(all)
    }

    /// 並び `known` を、ゲストの数 `many` と出力先 `out` へ書く。出力先が NULL なら今の数、他は渡された数だけ (足りない所は 0)
    /// 書き、数の番地には今の数との小さい方を書く。
    fn report<const N: usize>(mut self, known: &[[u32; N]], (many, out): (Va, Va)) -> Result<Answer, Halt> {
        let count = u32::try_from(known.len()).map_err(|_| missing("描く範囲の数"))?;
        if out.get() == 0 {
            self.guest.write(many, &count.to_le_bytes())?;
            return Ok(Answer::new(S_OK));
        }
        let [asked] = self.guest.words::<1>(many)?;
        if asked > MOST {
            return Err(Halt::Refused(D3d11CoreCase::ViewportCount.into()));
        }
        let mut bytes = Vec::new();
        let rows = known.iter().copied().chain(core::iter::repeat([0; N]));
        for (_, row) in (0..asked).zip(rows) {
            for word in row {
                bytes.extend(word.to_le_bytes());
            }
        }
        self.guest.write(out, &bytes)?;
        self.guest.write(many, &asked.min(count).to_le_bytes())?;
        Ok(Answer::new(S_OK))
    }

    /// 全ての範囲が正しければ、描く範囲の並び `new` を文脈 `context` に結び付ける。
    fn keep_viewports(&mut self, context: Id, new: Vec<[u32; 6]>) -> Result<Answer, Halt> {
        let mut sound = true;
        for words in &new {
            let near = viewport(*words).ok_or(Halt::Refused(D3d11CoreCase::FarViewport.into()))?;
            sound = sound && near;
        }
        if sound {
            pipeline_mut(self.objects, self.discarded, context)?.viewports = new;
        }
        Ok(Answer::new(S_OK))
    }
}

/// ID3D11DeviceContext::RSSetViewports。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い範囲、測っていない大きさ、読めない番地
/// - 後: 全ての範囲が正しければ渡した並びになり、一つでも誤れば何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub fn rs_set_viewports(mut view: Contexts<'_>, (this, count, at): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let new = view.list::<6>(count.0, at)?;
    view.keep_viewports(id, new)
}

/// ID3D10Device1::RSSetViewports。
///
/// # 契約
/// - 拒む: [`rs_set_viewports`] の拒むもの
/// - 後: D3D10_VIEWPORT の整数を float にして、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub fn rs_set_viewports10(mut view: Contexts<'_>, (this, count, at): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let mut new = view.list::<6>(count.0, at)?;
    for words in &mut new {
        *words = from_ten(*words);
    }
    view.keep_viewports(id, new)
}

/// ID3D11DeviceContext::RSGetViewports。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い範囲、読み書きできない番地
/// - 後: 出力先が NULL なら今の数、他は今の範囲を渡された数だけ (足りない所は 0) 書く @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub fn rs_get_viewports(view: Contexts<'_>, (this, many, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let known = pipeline(view.objects, id)?.viewports.clone();
    view.report(&known, (many, out))
}

/// ID3D10Device1::RSGetViewports。
///
/// # 契約
/// - 拒む: [`rs_get_viewports`] の拒むもの
/// - 後: 今の範囲を D3D10_VIEWPORT で、直ちの文脈の取り出しと同じ数だけ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub fn rs_get_viewports10(view: Contexts<'_>, (this, many, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let mut known = pipeline(view.objects, id)?.viewports.clone();
    for words in &mut known {
        *words = to_ten(*words);
    }
    view.report(&known, (many, out))
}

/// ID3D11DeviceContext::RSSetScissorRects。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い矩形、読めない番地
/// - 後: 全ての矩形が正しければ渡した並びになり、一つでも逆さなら何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub fn rs_set_scissor_rects(mut view: Contexts<'_>, (this, count, at): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let new = view.list::<4>(count.0, at)?;
    if new.iter().all(|rect| scissor(*rect)) {
        pipeline_mut(view.objects, view.discarded, id)?.scissors = new;
    }
    Ok(Answer::new(S_OK))
}

/// ID3D11DeviceContext::RSGetScissorRects。
///
/// # 契約
/// - 拒む: 文脈でない、16 より多い矩形、読み書きできない番地
/// - 後: 出力先が NULL なら今の数、他は今の矩形を渡された数だけ (足りない所は 0) 書く @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub fn rs_get_scissor_rects(view: Contexts<'_>, (this, many, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let id = context(view.objects, this.0)?;
    let known = pipeline(view.objects, id)?.scissors.clone();
    view.report(&known, (many, out))
}
