//! IDirect3D9 の、実機で測ったアダプターの答えの表の引き方。表の中身は呼ぶ側が渡す。
//!
//! 表に無い問いは測っていないので `None`。

use sake_num::host_len;
use sake_winapi::args::{D3dFormat, Index};

use super::bits::X8R8G8B8;
use crate::common::queries::{Columns, answer_at, Caps as Known, Changes, DeviceType, FormatQuery, SampleQuery, TypeQuery, Wanted, caps_of, changed};
use crate::common::{Answer, Identifier, identified};

#[cfg(test)]
pub(crate) mod tests;

/// D3DCAPS9 の語の数。
pub const CAPS: usize = 76;

/// D3DADAPTER_IDENTIFIER9 のバイト数。
pub const IDENTIFIER: usize = 1100;

/// HAL の装置の種類 (D3DDEVTYPE_HAL)。
pub const HAL: DeviceType = DeviceType(1);

/// 装置の種類ごとの GetDeviceCaps。
pub type Caps = Known<CAPS>;

/// 形式ごとの表示モード。
pub type Modes = (u32, &'static [[u32; 4]]);

/// CheckDeviceMultiSampleType の、装置の種類と形式と窓かごとの、標本の数の順の答えと質の数。
pub type Samples = ((u32, u32, bool), [(Answer, u32); 17]);

/// CheckDeviceFormatConversion の問い。
#[derive(Clone, Copy, Debug)]
pub struct ConversionQuery {
    /// 装置の種類。
    pub device: DeviceType,
    /// 元の形式。
    pub source: u32,
    /// 写し先の形式。
    pub target: u32,
}

/// 測った答えの表。
#[derive(Debug)]
pub struct Tables {
    /// 旗ごとの D3DADAPTER_IDENTIFIER9。
    pub identifiers: &'static [Identifier<3>],
    /// 形式ごとの表示モード。
    pub modes: &'static [Modes],
    /// 今の表示モード (幅・高さ・更新の速さ・形式)。
    pub display_mode: [u32; 4],
    /// `types` の列の形式。
    pub display_formats: &'static [u32],
    /// CheckDeviceFormat と CheckDepthStencilMatch の答え。
    pub columns: Columns<18, 10>,
    /// 装置の種類ごとの GetDeviceCaps。
    pub adapter_caps: &'static [Caps],
    /// CheckDeviceType の、装置の種類とアダプターの形式ごとの、全画面と窓の答え。
    pub types: &'static [((u32, u32), [[Answer; 2]; 8])],
    /// CheckDeviceMultiSampleType の答え。
    pub samples: &'static [Samples],
    /// CheckDeviceFormatConversion の、HAL の X8R8G8B8 へ写す元の形式と答え。
    pub conversions: &'static [(u32, Answer)],
    /// 振る舞いの旗ごとの、HAL の D3DCAPS9 と違う語の番号と値。
    pub device_caps: &'static [(u32, Changes)],
}

impl Tables {
    /// 形式 `format` の表示モードの列。
    ///
    /// # 契約
    /// - 拒む: 測っていない形式なら `None`
    /// - 後: 実機の列 @test(tests::modes_are_listed_by_format)
    #[must_use]
    pub fn modes_of(&self, format: u32) -> Option<&'static [[u32; 4]]> {
        self.modes.iter().find(|(known, _)| *known == format).map(|(_, modes)| *modes)
    }

    /// 形式 `format` の表示モードの数。
    ///
    /// # 契約
    /// - 拒む: 測っていない形式なら `None`
    /// - 後: 実機の数 @test(tests::modes_are_listed_by_format)
    #[must_use]
    pub fn mode_count(&self, format: u32) -> Option<u32> {
        u32::try_from(self.modes_of(format)?.len()).ok()
    }

    /// 形式 `format` の `index` 番目の D3DDISPLAYMODE。
    ///
    /// # 契約
    /// - 拒む: 測っていない形式か、無い番号なら `None`
    /// - 後: 幅・高さ・更新の速さ・形式 @test(tests::modes_are_listed_by_format)
    #[must_use]
    pub fn mode(&self, D3dFormat(format): D3dFormat, Index(index): Index) -> Option<&'static [u32; 4]> {
        self.modes_of(format)?.get(host_len(index))
    }

    /// 装置の種類 `device` の GetDeviceCaps。
    ///
    /// # 契約
    /// - 拒む: 測っていない種類なら `None`
    /// - 後: 実機の答えと D3DCAPS9 @test(tests::a_behavior_changes_only_the_hal_words)
    #[must_use]
    pub fn adapter_caps(&self, device: DeviceType) -> Option<&'static Caps> {
        caps_of(self.adapter_caps, device)
    }

    /// 振る舞いの旗 `behavior` で作った HAL の装置の D3DCAPS9。
    ///
    /// # 契約
    /// - 拒む: 測っていない旗なら `None`
    /// - 後: HAL の D3DCAPS9 の、旗で変わる語を実機の値にしたもの @test(tests::a_behavior_changes_only_the_hal_words)
    #[must_use]
    pub fn device_caps(&self, behavior: u32) -> Option<[u32; CAPS]> {
        changed(self.adapter_caps(HAL)?.words, self.device_caps, behavior)
    }

    /// 旗 `flags` の D3DADAPTER_IDENTIFIER9。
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
        let pair = answer_at(self.types, &(query.device.0, query.display), self.display_formats, &query.back)?;
        let [full, window] = pair;
        Some(if query.windowed { window } else { full })
    }

    /// 今の表示の HAL の装置が `wanted` を作れるか。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: CheckDeviceFormat が D3D_OK なら真 @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn creatable(&self, wanted: Wanted) -> Option<bool> {
        let [_, _, _, display] = self.display_mode;
        Some(self.columns.device_format(FormatQuery { device: HAL, display, wanted })? == Answer::Ok)
    }

    /// CheckDeviceMultiSampleType の答えと質の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `None`
    /// - 後: 実機の答えと質の数 @test(tests::answers_are_looked_up_by_their_columns)
    #[must_use]
    pub fn samples(&self, query: SampleQuery) -> Option<(Answer, u32)> {
        let (_, answers) = self.samples.iter().find(|(key, _)| *key == (query.device.0, query.format, query.windowed))?;
        answers.get(host_len(query.count)).copied()
    }

    /// CheckDeviceFormatConversion の答え。
    ///
    /// # 契約
    /// - 拒む: HAL の装置で X8R8G8B8 へ写す、測った元の形式でなければ `None`
    /// - 後: 実機の答え @test(tests::only_the_hal_conversions_are_known)
    #[must_use]
    pub fn conversion(&self, ConversionQuery { device, source, target }: ConversionQuery) -> Option<Answer> {
        if (device, target) != (HAL, X8R8G8B8) {
            return None;
        }
        self.conversions.iter().find(|(format, _)| *format == source).map(|(_, answer)| *answer)
    }
}
