//! IDirect3D8・9 のアダプターへの問いと、表の引き方。表の中身は DLL ごとに持つ。

use crate::common::Answer;

#[cfg(test)]
mod tests;

/// 装置の種類ごとの GetDeviceCaps。`N` は D3DCAPS の語の数。
#[derive(Debug)]
pub struct Caps<const N: usize> {
    /// 装置の種類 (D3DDEVTYPE)。
    pub kind: u32,
    /// 答え。
    pub answer: Answer,
    /// 書いた D3DCAPS。
    pub words: [u32; N],
}

/// 振る舞いの旗で変わる、D3DCAPS の語の番号と値。
pub type Changes = &'static [(usize, u32)];

/// 装置の種類 (D3DDEVTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceType(pub u32);

/// CheckDeviceType の問い。
#[derive(Clone, Copy, Debug)]
pub struct TypeQuery {
    /// 装置の種類。
    pub device: DeviceType,
    /// アダプターの形式。
    pub display: u32,
    /// 裏の面の形式。
    pub back: u32,
    /// 窓で出すか。
    pub windowed: bool,
}

/// 作る物の、使い道と資源の種類と形式。
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    /// 使い道 (D3DUSAGE)。
    pub usage: u32,
    /// 資源の種類 (D3DRESOURCETYPE)。
    pub resource: u32,
    /// 形式 (D3DFORMAT)。
    pub format: u32,
}

/// CheckDeviceFormat の問い。
#[derive(Clone, Copy, Debug)]
pub struct FormatQuery {
    /// 装置の種類。
    pub device: DeviceType,
    /// アダプターの形式。
    pub display: u32,
    /// 作る物。
    pub wanted: Wanted,
}

/// CheckDepthStencilMatch の問い。
#[derive(Clone, Copy, Debug)]
pub struct DepthQuery {
    /// 装置の種類。
    pub device: DeviceType,
    /// アダプターの形式。
    pub display: u32,
    /// 描く先の形式。
    pub target: u32,
    /// 深度の形式。
    pub depth: u32,
}

/// CheckDeviceMultiSampleType の問い。
#[derive(Clone, Copy, Debug)]
pub struct SampleQuery {
    /// 装置の種類。
    pub device: DeviceType,
    /// 面の形式。
    pub format: u32,
    /// 窓で出すか。
    pub windowed: bool,
    /// 標本の数。
    pub count: u32,
}

/// 使い道と深度の形式の列で引く、CheckDeviceFormat と CheckDepthStencilMatch の答え。`USES`・`DEPTHS` は列の数。
#[derive(Debug)]
pub struct Columns<const USES: usize, const DEPTHS: usize> {
    /// `formats` の列の使い道と資源の種類。
    pub uses: &'static [(u32, u32)],
    /// CheckDeviceFormat の答え。
    pub formats: &'static [((u32, u32, u32), [Answer; USES])],
    /// `depths` の列の形式。
    pub depth_formats: &'static [u32],
    /// CheckDepthStencilMatch の答え。
    pub depths: &'static [((u32, u32, u32), [Answer; DEPTHS])],
}

impl<const USES: usize, const DEPTHS: usize> Columns<USES, DEPTHS> {
    /// CheckDeviceFormat。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::the_columns_are_found_by_their_keys)
    #[must_use]
    pub fn device_format(&self, FormatQuery { device, display, wanted }: FormatQuery) -> Option<Answer> {
        answer_at(self.formats, &(device.0, display, wanted.format), self.uses, &(wanted.usage, wanted.resource))
    }

    /// CheckDepthStencilMatch。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::the_columns_are_found_by_their_keys)
    #[must_use]
    pub fn depth_match(&self, query: DepthQuery) -> Option<Answer> {
        answer_at(self.depths, &(query.device.0, query.display, query.target), self.depth_formats, &query.depth)
    }
}

/// 装置の種類 `device` の GetDeviceCaps。
///
/// # 契約
/// - 拒む: 測っていない種類なら `None`
/// - 後: 実機の答えと D3DCAPS @test(tests::a_behavior_changes_only_its_words)
#[must_use]
pub fn caps_of<const N: usize>(known: &'static [Caps<N>], device: DeviceType) -> Option<&'static Caps<N>> {
    known.iter().find(|caps| caps.kind == device.0)
}

/// `words` の、振る舞いの旗 `behavior` で変わる語を実機の値にしたもの。
///
/// # 契約
/// - 拒む: 測っていない旗なら `None`
/// - 後: `changes` の語だけが違う @test(tests::a_behavior_changes_only_its_words)
#[must_use]
pub fn changed<const N: usize>(mut words: [u32; N], changes: &[(u32, Changes)], behavior: u32) -> Option<[u32; N]> {
    let (_, changes) = changes.iter().find(|(known, _)| *known == behavior)?;
    for (index, value) in *changes {
        *words.get_mut(*index)? = *value;
    }
    Some(words)
}

/// 鍵 `key` の行の、鍵の並び `columns` の `column` の番号の答え。
///
/// # 契約
/// - 拒む: 無い行か列なら `None`
/// - 後: その行のその列 @test(tests::a_column_is_found_by_its_key)
#[must_use]
pub fn answer_at<K: PartialEq, C: PartialEq, V: Copy, const N: usize>(rows: &[(K, [V; N])], key: &K, columns: &[C], column: &C) -> Option<V> {
    let at = columns.iter().position(|known| known == column)?;
    let (_, answers) = rows.iter().find(|(known, _)| known == key)?;
    answers.get(at).copied()
}
