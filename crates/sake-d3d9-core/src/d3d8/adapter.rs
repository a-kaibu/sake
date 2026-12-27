//! 実機で測ったアダプターの答えの表の引き方。表の中身は呼ぶ側が渡す。
//!
//! 表に無い問いは測っていないので `None`。

use super::device::mode_at;
use crate::common::{Answer, Identifier, identified};

#[cfg(test)]
pub(crate) mod tests;

/// D3DCAPS8 の語の数。
pub const CAPS: usize = 53;

/// D3DADAPTER_IDENTIFIER8 のバイト数。
pub const IDENTIFIER: usize = 1068;

/// 装置の種類ごとの GetDeviceCaps。
#[derive(Debug)]
pub struct Caps {
    /// 装置の種類 (D3DDEVTYPE)。
    pub kind: u32,
    /// 答え。
    pub answer: Answer,
    /// 書いた D3DCAPS8。
    pub words: [u32; CAPS],
}

/// 装置の種類ごとの答えと、GetDeviceCaps の旗で変わる語。
pub type Changes = &'static [(usize, u32)];

/// 測った答えの表。
#[derive(Debug)]
pub struct Tables {
    /// 旗ごとの D3DADAPTER_IDENTIFIER8。
    pub identifiers: &'static [Identifier<2>],
    /// X8R8G8B8 の表示の形の幅・高さ・更新の速さ。
    pub modes: &'static [[u32; 3]],
    /// 今の表示モード (幅・高さ・更新の速さ・形式)。
    pub display_mode: [u32; 4],
    /// `types` の列の形式。
    pub display_formats: &'static [u32],
    /// `depths` の列の形式。
    pub depth_formats: &'static [u32],
    /// `formats` の列の使い道と資源の種類。
    pub uses: &'static [(u32, u32)],
    /// 装置の種類ごとの GetDeviceCaps。
    pub adapter_caps: &'static [Caps],
    /// CheckDeviceType の、装置の種類とアダプターの形式ごとの、全画面と窓の答え。
    pub types: &'static [((u32, u32), [[Answer; 2]; 7])],
    /// CheckDeviceFormat の答え。
    pub formats: &'static [((u32, u32, u32), [Answer; 17])],
    /// CheckDepthStencilMatch の答え。
    pub depths: &'static [((u32, u32, u32), [Answer; 7])],
    /// CheckDeviceMultiSampleType の、標本の数の順の答え。
    pub samples: &'static [((u32, u32, u32), [Answer; 18])],
    /// 振る舞いの旗ごとの、HAL の D3DCAPS8 と違う語の番号と値。
    pub device_caps: &'static [(u32, Changes)],
}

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

impl Tables {
    /// 表示の形の幅と高さの全て。
    ///
    /// # 契約
    /// - 後: EnumAdapterModes の形の大きさ @test(tests::the_modes_come_twice)
    pub fn mode_sizes(&self) -> impl Iterator<Item = (u32, u32)> {
        self.modes.iter().map(|[width, height, _]| (*width, *height))
    }

    /// EnumAdapterModes の番号の全ての数。
    ///
    /// # 契約
    /// - 後: X8R8G8B8 と R5G6B5 の表示モードの数の和 @test(tests::the_modes_come_twice)
    #[must_use]
    pub fn mode_count(&self) -> u32 {
        self.modes.iter().map(|_| 2).sum()
    }

    /// `index` 番目の D3DDISPLAYMODE。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら `None`
    /// - 後: 幅・高さ・更新の速さ・形式 (X8R8G8B8 の全ての後に、同じ大きさの R5G6B5) @test(tests::the_modes_come_twice)
    #[must_use]
    pub fn mode(&self, index: u32) -> Option<[u32; 4]> {
        mode_at(self.modes, index)
    }

    /// 装置の種類 `device` の GetDeviceCaps。
    ///
    /// # 契約
    /// - 拒む: 測っていない種類なら `None`
    /// - 後: 実機の答えと D3DCAPS8 @test(tests::a_behavior_changes_only_its_words)
    #[must_use]
    pub fn adapter_caps(&self, device: DeviceType) -> Option<&'static Caps> {
        self.adapter_caps.iter().find(|caps| caps.kind == device.0)
    }

    /// 種類 `device`、振る舞いの旗 `behavior` で作った装置の D3DCAPS8。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 装置の種類の D3DCAPS8 の、旗で変わる語を実機の値にしたもの @test(tests::a_behavior_changes_only_its_words)
    #[must_use]
    pub fn device_caps(&self, device: DeviceType, behavior: u32) -> Option<[u32; CAPS]> {
        let (_, changes) = self.device_caps.iter().find(|(known, _)| *known == behavior)?;
        let mut words = self.adapter_caps(device)?.words;
        for (index, value) in *changes {
            *words.get_mut(*index)? = *value;
        }
        Some(words)
    }

    /// 旗 `flags` の D3DADAPTER_IDENTIFIER8。
    ///
    /// # 契約
    /// - 拒む: 受けない旗なら `None`
    /// - 後: 構造体のバイト @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn identifier(&self, flags: u32) -> Option<[u8; IDENTIFIER]> {
        identified(self.identifiers, flags)
    }

    /// CheckDeviceType。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn device_type(&self, query: TypeQuery) -> Option<Answer> {
        let column = self.display_formats.iter().position(|format| *format == query.back)?;
        let (_, answers) = self.types.iter().find(|(key, _)| *key == (query.device.0, query.display))?;
        answers.get(column)?.get(usize::from(query.windowed)).copied()
    }

    /// CheckDeviceFormat。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn device_format(&self, FormatQuery { device, display, wanted }: FormatQuery) -> Option<Answer> {
        let column = self.uses.iter().position(|known| *known == (wanted.usage, wanted.resource))?;
        let (_, answers) = self.formats.iter().find(|(key, _)| *key == (device.0, display, wanted.format))?;
        answers.get(column).copied()
    }

    /// 今の表示の HAL の装置が `wanted` を作れるか。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: CheckDeviceFormat が D3D_OK なら真 @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn creatable(&self, wanted: Wanted) -> Option<bool> {
        let [_, _, _, display] = self.display_mode;
        Some(self.device_format(FormatQuery { device: DeviceType(1), display, wanted })? == Answer::Ok)
    }

    /// CheckDepthStencilMatch。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn depth_match(&self, query: DepthQuery) -> Option<Answer> {
        let column = self.depth_formats.iter().position(|format| *format == query.depth)?;
        let (_, answers) = self.depths.iter().find(|(key, _)| *key == (query.device.0, query.display, query.target))?;
        answers.get(column).copied()
    }

    /// CheckDeviceMultiSampleType。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答え @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn samples(&self, query: SampleQuery) -> Option<Answer> {
        let (_, answers) = self.samples.iter().find(|(key, _)| *key == (query.device.0, query.format, u32::from(query.windowed)))?;
        answers.get(usize::try_from(query.count).ok()?).copied()
    }
}
