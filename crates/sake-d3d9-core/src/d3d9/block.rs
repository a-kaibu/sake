//! 状態のブロックの覚える値と、取り直し・適用の計算。
//!
//! 記録したブロックは触った状態だけを、種類で作ったブロックは種類の覆う状態だけを戻す (guest/d3d9block.golden)。

use sake_save::Save;

use super::state::{Key, State, Values, Words};

/// 頂点シェーダーの浮動小数点の定数の数 (画素シェーダーはこれより少ない)。
const FLOATS: u32 = 256;

/// ブロックの覆う状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Scope {
    /// D3DSTATEBLOCKTYPE の種類。
    #[save(1)]
    Kind(#[save(1)] u32),
    /// 記録で触った状態。
    #[save(2)]
    Recorded,
}

/// IDirect3DStateBlock9 の状態。
#[derive(Debug, Save)]
pub struct Block {
    /// 装置のオブジェクト。
    #[save(1)]
    pub device: u32,
    /// 覆う状態。
    #[save(2)]
    scope: Scope,
    /// 覚えている値。種類で作ったブロックの覆う状態でここに無いものは、最初の値。
    #[save(3)]
    pub values: Values,
}

/// 適用が装置の状態にする変更。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// 値を据える。
    Set(Key, Words),
    /// 最初の値に戻す。
    Clear(Key),
}

impl Block {
    /// 装置 `device` の状態 `state` から作る、種類 `kind` のブロック。
    ///
    /// # 契約
    /// - 後: [`first_values`] を覚えたブロック @test(sake::guests d3d9block::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (知らない種類は何も覆わない)
    #[must_use]
    pub fn new(device: u32, kind: u32, state: &State) -> Self {
        Block { device, scope: Scope::Kind(kind), values: first_values(kind, state) }
    }

    /// 装置 `device` の、記録した値 `values` のブロック。
    ///
    /// # 契約
    /// - 後: 記録で触った状態だけを覆うブロック @test(sake::guests d3d9block::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[must_use]
    pub const fn recorded(device: u32, values: Values) -> Self {
        Block { device, scope: Scope::Recorded, values }
    }

    /// 装置の状態 `state` から取り直した値。
    ///
    /// # 契約
    /// - 後: 覆う状態の今の値。装置が値を持たない光は前に覚えた値のまま @test(sake::guests d3d9block::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[must_use]
    pub fn captured(&self, state: &State) -> Values {
        match self.scope {
            Scope::Recorded => {
                let mut now = Values::new();
                for (key, before) in &self.values {
                    now.insert(*key, state.value(*key).map_or_else(|| before.clone(), |words| taken(*key, words)));
                }
                now
            }
            Scope::Kind(kind) => {
                let mut now = Values::new();
                for (key, words) in &state.values {
                    if key.covered(kind) {
                        now.insert(*key, taken(*key, words.all()));
                    }
                }
                now
            }
        }
    }

    /// 状態が `state` の装置へ適用するときの、行う順の変更。
    ///
    /// # 契約
    /// - 後: 覚えている値を据え、[`Block::cleared`] の状態を最初の値に戻す変更 @test(sake::guests d3d9block::the_default_host_matches_windows) @test(tests::applying_brings_back_what_was_captured)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[must_use]
    pub fn applied(&self, state: &State) -> Vec<Change> {
        let mut changes: Vec<Change> = self.values.iter().map(|(key, words)| Change::Set(*key, words.clone())).collect();
        changes.extend(self.cleared(&state.values).into_iter().map(Change::Clear));
        changes
    }

    /// 値が `now` の装置へ適用するとき、最初の値に戻す状態。
    ///
    /// # 契約
    /// - 後: 種類で作ったブロックの覆う状態のうち、装置が値を持ちブロックが持たないもの。最初の値の無い光は入らない @test(sake::guests d3d9block::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (番号を比べるだけ)
    fn cleared(&self, now: &Values) -> Vec<Key> {
        let Scope::Kind(kind) = self.scope else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for key in now.keys() {
            if key.covered(kind) && key.readable() && !matches!(key, Key::Light(_) | Key::LightOn(_)) && !self.values.contains_key(key) {
                found.push(*key);
            }
        }
        found
    }
}

/// 状態 `key` の値 `words` を装置から写した値。
///
/// 実機 (guest/d3d9block.golden) は頂点の流れの始まりを覚えず、戻した流れはいつも 0 バイト目から始まる。
///
/// # 契約
/// - 後: 頂点の流れなら始まりが 0 の、他はそのままの値 @test(sake::guests d3d9block::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
fn taken(key: Key, words: &[u32]) -> Words {
    match (key, words) {
        (Key::Stream(_), [buffer, _, stride]) => [*buffer, 0, *stride].as_slice().into(),
        _ => words.into(),
    }
}

/// 種類 `kind` のブロックを作るときに状態 `state` から覚える値。
///
/// # 契約
/// - 後: 覆う状態の [`Key::first_source`] の値。どれも装置が値を持つものだけ @test(sake::guests d3d9block::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
fn first_values(kind: u32, state: &State) -> Values {
    let mut found = Values::new();
    // 後ろの半分の定数は前の半分から写すので、装置が値を持たない番号も現れる。
    let mut keys: Vec<Key> = state.values.keys().copied().collect();
    for register in 0..FLOATS {
        for key in [Key::VertexFloat(register), Key::PixelFloat(register)] {
            if key.known() {
                keys.push(key);
            }
        }
    }
    for key in keys {
        if let (true, Some(words)) = (key.covered(kind), state.values.get(&key.first_source())) {
            found.insert(key, taken(key, words.all()));
        }
    }
    found
}

#[cfg(test)]
mod tests;
