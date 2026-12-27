//! 段の引数と置き場 (D3DTA_*)。

use super::*;

/// 引数の読む色 (D3DTA_SELECTMASK)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// 頂点の色。
    Diffuse,
    /// 前の段の答え。
    Current,
    /// 段のテクスチャ。
    Texture,
    /// D3DRS_TEXTUREFACTOR。
    Factor,
    /// 頂点の反射の色。
    Specular,
    /// 前の段が D3DTSS_RESULTARG で置いた、計算の途中の値。
    Temp,
}

/// 段の答えの置き場 (D3DTSS_RESULTARG)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    /// CURRENT。
    Current,
    /// TEMP。
    Temp,
}

/// 演算の引数 (D3DTA)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Argument {
    /// 読む色。
    pub(super) source: Source,
    /// アルファを四つに広げるか。
    pub(super) replicate: bool,
    /// 1 から引くか。
    pub(super) complement: bool,
}

impl Argument {
    /// 語 `word` の引数。
    ///
    /// # 契約
    /// - 拒む: 測っていない色や印なら `None`
    /// - 後: 読む色と二つの印 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn of(word: u32) -> Option<Self> {
        let source = match word & !0x30 {
            0 => Source::Diffuse,
            1 => Source::Current,
            2 => Source::Texture,
            3 => Source::Factor,
            4 => Source::Specular,
            5 => Source::Temp,
            _ => return None,
        };
        Some(Argument { source, replicate: word & 0x20 != 0, complement: word & 0x10 != 0 })
    }

    /// 色 `source` を、印を付けずに読む引数。
    ///
    /// # 契約
    /// - 後: 二つの印のどちらも無い引数 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    pub(super) const fn plain(source: Source) -> Self {
        Argument { source, replicate: false, complement: false }
    }
}

/// 色かアルファの一つの演算と、読む引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Combine {
    /// 演算。
    pub(super) operation: Operation,
    /// 零番目・一つ目・二つ目の引数。読まなければ `None`。
    pub(super) arguments: [Option<Argument>; 3],
}

impl Combine {
    /// 番号 `operation` と引数の語 `arguments` (零番目・一つ目・二つ目)。
    ///
    /// # 契約
    /// - 拒む: 演算の読む引数が [`Argument::of`] の拒むものなら `None`
    /// - 後: 読む引数だけを持つ演算 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn of(operation: u32, arguments: [u32; 3]) -> Option<Self> {
        let operation = Operation::of(operation);
        let mut read = [None; 3];
        if operation != Operation::Disable {
            for ((made, word), used) in read.iter_mut().zip(arguments).zip(operation.reads()) {
                if used {
                    *made = Some(Argument::of(word)?);
                }
            }
        }
        Some(Combine { operation, arguments: read })
    }

    /// 引数のどれかが `source` を読むか。
    ///
    /// # 契約
    /// - 後: 演算の読む引数の中にあれば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn uses(&self, source: Source) -> bool {
        self.arguments.iter().flatten().any(|argument| argument.source == source)
    }

    /// テクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 引数か、演算の割合がテクスチャなら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn uses_texture(&self) -> bool {
        self.operation.mixes_texture() || self.uses(Source::Texture)
    }
}
