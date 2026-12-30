//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) の説明を返す。
//!
//! 実機 (guest/d3d11make.golden・d3d10state.golden・d3d11state.golden・d3d11later.golden): 直した説明を、尋ねた版の並びで書く。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::child::Child;
use super::parts::State;
use crate::cases::D3d11CoreCase;
use crate::lives::Objects;
use crate::states::{Class, described10, described101};

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// 説明を尋ねる関数が見る、オブジェクトの表とゲストのメモリ。
pub struct Described<'a> {
    /// オブジェクトの表。
    pub objects: &'a Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl<'a> Described<'a> {
    /// 面 `this` のオブジェクトの種類。
    pub(super) fn object(&self, this: ComObject) -> Result<&'a Kind, Halt> {
        let object = self.objects.id(this.0).and_then(|id| self.objects.get(id));
        object.map(|object| &object.kind).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))
    }

    /// 面 `this` の、種類 `class` の状態。
    fn state(&self, this: ComObject, class: Class) -> Result<&'a State, Halt> {
        let Kind::Child(Child::State(state)) = self.object(this)? else {
            return Err(Halt::Refused(D3d11CoreCase::NotState.into()));
        };
        if state.class == class { Ok(state) } else { Err(Halt::Refused(D3d11CoreCase::NotState.into())) }
    }

    /// `words` のはじめの `most` 語を、小さい端が先の 4 バイトずつ `out` へ書く。
    pub(super) fn put(mut self, out: Va, words: &[u32], most: usize) -> Result<Answer, Halt> {
        let mut bytes = Vec::new();
        for word in words.iter().take(most) {
            bytes.extend(word.to_le_bytes());
        }
        self.guest.write(out, &bytes)?;
        Ok(Answer::new(S_OK))
    }

    /// 状態の説明のはじめの `most` 語を書く。
    fn first(self, this: ComObject, class: Class, out: Va, most: usize) -> Result<Answer, Halt> {
        let state = self.state(this, class)?;
        self.put(out, &state.desc, most)
    }
}

/// ID3D11BlendState::GetDesc。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先
/// - 後: [`described101`] の語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn blend_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    blend_desc101(view, (this, out))
}

/// ID3D10BlendState1::GetDesc (ID3D10BlendState と共通)。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先
/// - 後: [`described10`] の語を書く @test(sake::guests d3d10state::the_default_host_matches_windows)
pub fn blend_desc10(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = described10(&view.state(this, Class::Blend)?.desc);
    view.put(out, &words, words.len())
}

/// ID3D10BlendState1::GetDesc1。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先
/// - 後: [`described101`] の語を書く @test(sake::guests d3d10state::the_default_host_matches_windows)
pub fn blend_desc101(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = described101(&view.state(this, Class::Blend)?.desc);
    view.put(out, &words, words.len())
}

/// ID3D11BlendState1::GetDesc1。
///
/// # 契約
/// - 拒む: 混ぜ方の状態でないか、書けない出力先
/// - 後: 直した説明を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
pub fn blend_desc1(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    view.first(this, Class::Blend, out, usize::MAX)
}

/// ID3D11DepthStencilState::GetDesc。
///
/// # 契約
/// - 拒む: 深さとステンシルの状態でないか、書けない出力先
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn depth_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    view.first(this, Class::Depth, out, usize::MAX)
}

/// ID3D11RasterizerState::GetDesc。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先
/// - 後: 直した説明の、版 0 の 10 語を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn raster_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    view.first(this, Class::Raster, out, 10)
}

/// ID3D11RasterizerState1::GetDesc1。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先
/// - 後: 直した説明の、版 1 の 11 語を書く @test(sake::guests d3d11state::the_default_host_matches_windows)
pub fn raster_desc1(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    view.first(this, Class::Raster, out, 11)
}

/// ID3D11RasterizerState2::GetDesc2。
///
/// # 契約
/// - 拒む: 塗り方の状態でないか、書けない出力先
/// - 後: 直した説明と保守的な塗り方の 12 語を書く (持っていない語は 0) @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn raster_desc2(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let state = view.state(this, Class::Raster)?;
    let mut words = [0_u32; 12];
    for (word, held) in words.iter_mut().zip(&state.desc) {
        *word = *held;
    }
    view.put(out, &words, words.len())
}

/// ID3D11SamplerState::GetDesc。
///
/// # 契約
/// - 拒む: 標本の取り方の状態でないか、書けない出力先
/// - 後: 直した説明を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn sampler_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    view.first(this, Class::Sampler, out, usize::MAX)
}
