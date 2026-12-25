//! オブジェクトに付けるデータ (SetPrivateData・GetPrivateData)。
//!
//! データはオブジェクトに一つで、どの面から付けても同じ (guest/d3d11make.golden)。ゲストのオブジェクトも付けられる
//! (guest/d3d11tags.golden)。参照を増やし、手放すのは、返した番地を受け取った `sake-dxgi` である。

use sake_save::Save;
use std::collections::BTreeMap;

/// 名前 (GUID) から付けたデータへ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Private(BTreeMap<[u8; 16], Kept>);

/// 付けた一つのデータ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Kept {
    /// 写したバイト。
    #[save(1)]
    Bytes(#[save(1)] Vec<u8>),
    /// ゲストのオブジェクト (NULL もある)。
    #[save(2)]
    Object(#[save(1)] u32),
}

impl Kept {
    /// GetPrivateData の写すバイト。
    ///
    /// # 契約
    /// - 後: 写したバイトか、オブジェクトの番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どのバイトの並びでも (写すだけ)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Kept::Bytes(bytes) => bytes.clone(),
            Kept::Object(object) => object.to_le_bytes().to_vec(),
        }
    }

    /// 参照を持っているゲストのオブジェクト。
    ///
    /// # 契約
    /// - 拒む: バイトか NULL なら `None`
    /// - 後: オブジェクトの番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[must_use]
    pub const fn guest(&self) -> Option<u32> {
        match self {
            Kept::Bytes(_) | Kept::Object(0) => None,
            Kept::Object(object) => Some(*object),
        }
    }
}

impl Private {
    /// 参照を持っているゲストのオブジェクトの全て。
    ///
    /// # 契約
    /// - 後: 名前の順の番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[must_use]
    pub fn guests(&self) -> Vec<u32> {
        self.0.values().filter_map(Kept::guest).collect()
    }

    /// 名前 `name` のデータを `new` (`None` なら外す) に替え、前のデータを返す。
    ///
    /// # 契約
    /// - 後: 名前のデータが `new` で、他の名前は変わらない @test(tests::each_name_keeps_the_last_data)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前とデータはどの値でも (覚えるだけ)
    #[must_use = "前のデータのゲストのオブジェクトは参照を手放す"]
    #[flux_rs::spec(fn(&mut Self, [u8; 16], Option<Kept>) -> Option<Kept>)]
    pub fn replace(&mut self, name: [u8; 16], new: Option<Kept>) -> Option<Kept> {
        match new {
            Some(new) => self.0.insert(name, new),
            None => self.0.remove(&name),
        }
    }

    /// 名前 `name` のデータ。
    #[must_use]
    pub fn get(&self, name: &[u8; 16]) -> Option<&Kept> {
        self.0.get(name)
    }
}

/// GetPrivateData の答えと、写すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch {
    /// データが無い。大きさは 0。
    Missing,
    /// 大きさだけを答える。
    Size,
    /// 置き場が足りない。大きさは答える。
    Short,
    /// 写す。
    Copy,
}

/// `size` バイトの置き場 (`None` は NULL) に、`stored` バイトのデータ (`None` は無い) を求めた答え。
///
/// # 契約
/// - 後: 無ければ `Missing`、置き場が NULL なら `Size`、足りなければ `Short`、足りれば `Copy` @kani(dxgi_private_data_fits) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn fetch(stored: Option<usize>, room: Option<usize>) -> Fetch {
    match (stored, room) {
        (None, _) => Fetch::Missing,
        (Some(_), None) => Fetch::Size,
        (Some(stored), Some(room)) => if room < stored { Fetch::Short } else { Fetch::Copy },
    }
}

#[cfg(test)]
mod tests;
