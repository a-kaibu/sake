//! ピクセルシェーダー 1.1 の検査: 宣言の順、書いた印、命令の数。

use crate::win::cases::D3dx9Case;

use super::fault::Fault;
use super::operand::{Bank, Channels, Register};

/// 計算の命令の数の上限。
const MOST_ARITHMETIC: u32 = 8;

/// 今までの命令で決まった様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Written {
    /// def した定数 (番号のビット)。
    constants: u8,
    /// tex したテクスチャ (番号のビット)。
    textures: u8,
    /// 一時登録の書いた印。
    temporaries: [Channels; 2],
    /// 計算の命令の数。
    arithmetic: u32,
}

/// 番号 `number` のビット。
///
/// # 契約
/// - 後: `number` 番目のビットだけの値 (8 以上なら 0) @kani(d3dx_written_registers)
///
/// 篩型で絞らない: 番号はどの値でも (範囲の外は 0)
#[flux_rs::spec(fn(u8) -> u8)]
pub(super) fn bit(number: u8) -> u8 {
    1_u8.checked_shl(u32::from(number)).unwrap_or(0)
}

impl Written {
    /// 何も書いていない。
    pub(super) const NOTHING: Written = Written { constants: 0, textures: 0, temporaries: [Channels::NONE; 2], arithmetic: 0 };

    /// `def` の宣言。
    ///
    /// # 契約
    /// - 拒む: 定数でない登録なら `UnmeasuredSource`、二つの誤りが重なれば `UnmeasuredErrors`
    /// - 後: 他の命令の後なら `ConstantLate`、同じ定数の二度めなら `ConstantTwice`、他は `None` で宣言した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(super) fn define(&mut self, register: Register) -> Result<Option<Fault>, D3dx9Case> {
        if register.bank != Bank::Constant {
            return Err(D3dx9Case::UnmeasuredSource);
        }
        let late = self.arithmetic != 0 || self.textures != 0;
        let twice = self.constants & bit(register.number) != 0;
        let fault = match (late, twice) {
            (true, true) => return Err(D3dx9Case::UnmeasuredErrors),
            (true, false) => Some(Fault::ConstantLate),
            (false, true) => Some(Fault::ConstantTwice(register)),
            (false, false) => None,
        };
        self.constants |= bit(register.number);
        Ok(fault)
    }

    /// `tex` の宣言。
    ///
    /// # 契約
    /// - 拒む: テクスチャでない登録なら `UnmeasuredSource`、二つの誤りが重なれば `UnmeasuredErrors`
    /// - 後: 計算の命令の後なら `TextureLate`、同じ番号の二度めなら `TextureTwice`、大きい番号の後なら `TextureOrder`、他は `None`。どれでも宣言した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(super) fn sample(&mut self, register: Register) -> Result<Option<Fault>, D3dx9Case> {
        if register.bank != Bank::Texture {
            return Err(D3dx9Case::UnmeasuredSource);
        }
        let own = bit(register.number);
        let late = self.arithmetic != 0;
        let twice = self.textures & own != 0;
        let order = self.textures & !own > own;
        let fault = match (late, twice, order) {
            (false, false, false) => None,
            (true, false, false) => Some(Fault::TextureLate),
            (false, true, false) => Some(Fault::TextureTwice(register)),
            (false, false, true) => Some(Fault::TextureOrder),
            (_, _, _) => return Err(D3dx9Case::UnmeasuredErrors),
        };
        self.textures |= own;
        Ok(fault)
    }

    /// 計算の命令が `register` の `wanted` を読めるか。
    ///
    /// # 契約
    /// - 拒む: 読まない印も書いていないなら `UnmeasuredErrors` (知らせの `*` がどちらを指すかを測っていない)
    /// - 後: v と c と tex したテクスチャはいつでも読める。読む印を書いていなければ `Uninitialized` @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(super) fn read(self, register: Register, wanted: Channels) -> Result<Option<Fault>, D3dx9Case> {
        let missing = Channels::ALL.without(self.holds(register));
        if missing.without(missing.without(wanted)) == Channels::NONE {
            return Ok(None);
        }
        if missing.without(wanted) == Channels::NONE {
            Ok(Some(Fault::Uninitialized { register, missing }))
        } else {
            Err(D3dx9Case::UnmeasuredErrors)
        }
    }

    /// 登録の読める印。
    ///
    /// # 契約
    /// - 後: v と c は全て、テクスチャは tex していれば全て、一時登録は書いた印 @kani(d3dx_written_registers)
    #[flux_rs::spec(fn(Self, Register) -> Channels)]
    pub(super) fn holds(self, register: Register) -> Channels {
        match register.bank {
            Bank::Color | Bank::Constant => Channels::ALL,
            Bank::Texture if self.textures & bit(register.number) != 0 => Channels::ALL,
            Bank::Texture => Channels::NONE,
            Bank::Temporary => self.temporaries.get(usize::from(register.number)).copied().unwrap_or(Channels::NONE),
        }
    }

    /// 計算の命令が `register` の `mask` へ書く。
    ///
    /// # 契約
    /// - 拒む: v か、tex していないテクスチャへの書き込みなら `UnmeasuredSource`
    /// - 後: 命令の数が一つ増え、一時登録の印は `mask` を足したもの。定数への書き込みは `DestinationBank` @test(sake::guests asmps10::the_default_host_matches_windows) @kani(d3dx_written_registers)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, Register, Channels) -> Result<Option<Fault>, D3dx9Case>)]
    pub(super) fn write(&mut self, register: Register, mask: Channels) -> Result<Option<Fault>, D3dx9Case> {
        let fault = match register.bank {
            Bank::Constant => Some(Fault::DestinationBank),
            Bank::Color => return Err(D3dx9Case::UnmeasuredSource),
            Bank::Texture if self.textures & bit(register.number) == 0 => return Err(D3dx9Case::UnmeasuredSource),
            Bank::Texture | Bank::Temporary => None,
        };
        self.arithmetic = self.arithmetic.saturating_add(1);
        if register.bank == Bank::Temporary && let Some(held) = self.temporaries.get_mut(usize::from(register.number)) {
            *held = held.with(mask);
        }
        Ok(fault)
    }

    /// 文の終わりの検査。
    ///
    /// # 契約
    /// - 拒む: 二つの誤りが重なれば `UnmeasuredErrors`
    /// - 後: 出力 r0 に書いていない印があれば `OutputMissing`、計算の命令が 8 を超えれば `TooManyArithmetic`、他は `None` @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(super) fn finish(self) -> Result<Option<Fault>, D3dx9Case> {
        let missing = Channels::ALL.without(self.holds(Register { bank: Bank::Temporary, number: 0 }));
        match (missing != Channels::NONE, self.arithmetic > MOST_ARITHMETIC) {
            (true, true) => Err(D3dx9Case::UnmeasuredErrors),
            (true, false) => Ok(Some(Fault::OutputMissing(missing))),
            (false, true) => Ok(Some(Fault::TooManyArithmetic(self.arithmetic))),
            (false, false) => Ok(None),
        }
    }
}
