//! 問い合わせ・見え方・クラスのインスタンスを尋ねる方法。
//!
//! 実機 (guest/d3d11make.golden・d3d11planes.golden・d3d11linkage.golden)。

use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::child::Child;
use super::describing::Described;
use super::parts::View;
use crate::cases::D3d11CoreCase;
use crate::linkage::{Instance, copied};
use crate::query::{Query, size};

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

impl<'a> Described<'a> {
    /// 面 `this` の問い合わせ。
    pub(super) fn query(&self, this: ComObject) -> Result<&'a Query, Halt> {
        let Kind::Child(Child::Query(query)) = self.object(this)? else {
            return Err(Halt::Refused(D3d11CoreCase::NotQuery.into()));
        };
        Ok(query)
    }

    /// 面 `this` の見え方。
    fn view(&self, this: ComObject) -> Result<&'a View, Halt> {
        let Kind::Child(Child::View(view)) = self.object(this)? else {
            return Err(Halt::Refused(D3d11CoreCase::NotView.into()));
        };
        Ok(view)
    }

    /// 面 `this` のクラスのインスタンス。
    fn instance(&self, this: ComObject) -> Result<&'a Instance, Halt> {
        let Kind::Child(Child::Instance(_, instance)) = self.object(this)? else {
            return Err(Halt::Refused(D3d11CoreCase::NotInstance.into()));
        };
        Ok(instance)
    }

    /// 語を `out` へ書いて、答え `value` を返す。
    fn give(self, out: Va, words: &[u32], value: u32) -> Result<Answer, Halt> {
        self.put(out, words, words.len()).map(|_| Answer::new(value))
    }

    /// 名前を `room` のバイト数の `into` へ写し、終わりの 0 を含む長さを `room` へ書く。
    fn named(mut self, name: &[u8], (into, room): (Va, Va)) -> Result<Answer, Halt> {
        let [given] = self.guest.words::<1>(room)?;
        if into.get() != 0 {
            self.guest.write(into, &copied(name, given))?;
        }
        let length = u32::try_from(name.len()).ok().and_then(|length| length.checked_add(1)).ok_or(Halt::Broken(Broken::State("インスタンスの名前の長さ")))?;
        self.guest.write(room, &length.to_le_bytes())?;
        Ok(Answer::new(S_OK))
    }
}

/// ID3D11Query::GetDesc。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先
/// - 後: 種類と旗を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn query_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let query = view.query(this)?;
    view.give(out, &[query.kind, query.misc], S_OK)
}

/// ID3D11Query1::GetDesc1。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先
/// - 後: 種類・旗・文脈の種類を書く @test(sake::guests d3d11later::the_default_host_matches_windows)
pub fn query_desc1(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let query = view.query(this)?;
    view.give(out, &[query.kind, query.misc, query.context], S_OK)
}

/// ID3D11Asynchronous::GetDataSize。
///
/// # 契約
/// - 拒む: 問い合わせでない
/// - 後: 種類の答えのバイト数 @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn get_data_size(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let query = view.query(this)?;
    size(query.kind).map(Answer::new).ok_or(Halt::Broken(Broken::State("問い合わせの種類")))
}

/// ID3D11View::GetDesc。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先
/// - 後: 形・次元・番の範囲の、次元の使う語だけを書く @test(sake::guests d3d11make::the_default_host_matches_windows)
pub fn view_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = view.view(this)?.described().ok_or(Halt::Broken(Broken::State("見え方の次元")))?;
    view.give(out, &words, S_OK)
}

/// 版1の見え方の GetDesc1。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先
/// - 後: [`view_desc`] の語に、2D の次元は面の番号を足して書く @test(sake::guests d3d11planes::the_default_host_matches_windows)
pub fn view_desc1(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = view.view(this)?.described_later().ok_or(Halt::Broken(Broken::State("見え方の次元")))?;
    view.give(out, &words, S_OK)
}

/// D3D10 の見え方の GetDesc と GetDesc1。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先
/// - 後: 次元の使う語だけを書く。深さの説明に旗は無い @test(sake::guests d3d10view::the_default_host_matches_windows)
pub fn view_desc10(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = view.view(this)?.described_ten().ok_or(Halt::Broken(Broken::State("見え方の次元")))?;
    view.give(out, &words, S_OK)
}

/// ID3D11ClassInstance::GetDesc。
///
/// # 契約
/// - 拒む: インスタンスでないか、書けない出力先
/// - 後: 説明の 8 語 @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub fn instance_desc(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let instance = view.instance(this)?;
    view.give(out, &instance.desc, S_OK)
}

/// ID3D11ClassInstance::GetInstanceName。
///
/// # 契約
/// - 拒む: インスタンスでないか、読み書きできない番地
/// - 後: 尋ねた名前 (型から作ったものは空) を、入る分と 0 で写し、長さは名前の長さより一つ多い @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub fn instance_name(view: Described<'_>, (this, into, room): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let instance = view.instance(this)?;
    view.named(&instance.name, (into, room))
}

/// ID3D11ClassInstance::GetTypeName。
///
/// # 契約
/// - 拒む: インスタンスでないか、読み書きできない番地
/// - 後: 型の名前 (名前で尋ねたものは空) を、入る分と 0 で写し、長さは名前の長さより一つ多い @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub fn instance_type_name(view: Described<'_>, (this, into, room): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let instance = view.instance(this)?;
    view.named(&instance.kind, (into, room))
}
