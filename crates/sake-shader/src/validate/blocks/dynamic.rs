//! ps_3_0 の、実行で決まる流れの中の勾配を使う命令 (0x435、Windows 実機 guest/d3d9ps3.golden の dyn_*)。
//!
//! r# を元にする texld・texldb・texldp・dsx・dsy は、実行で決まる分岐の中、述語付き、実行で決まる呼び出しの先、
//! break のある繰り返し (その繰り返しの直下) に書けない。

use sake_save::Save;

use super::{Block, Blocks, Moved};

/// 開いている一つの繰り返し。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Looping {
    /// break があったか。
    broke: bool,
    /// まだ報告していない、直下の勾配を使う命令の数。
    sampled: u32,
    /// 直下から呼んだ番号。
    calls: Vec<u32>,
}

impl Blocks {
    /// 今の所が実行で決まる流れの中か (述語は数えない)。
    ///
    /// # 契約
    /// - 後: 動的な分岐の中、実行で決まる呼び出しの先、直下の繰り返しに break があれば真 @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(in super::super) fn varying(&self) -> bool {
        self.open.iter().any(|block| matches!(block, Block::Branch { dynamic: true, .. }))
            || self.current().is_some_and(|label| label.varying)
            || self.loops_open.last().is_some_and(|looping| looping.broke)
    }

    /// 勾配を使う命令を一つ覚え、今の所で誤りなら真。
    ///
    /// # 契約
    /// - 後: 実行で決まる所か述語付きなら真。他は直下の繰り返しに数える @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(in super::super) fn gradient(&mut self, predicated: bool) -> bool {
        if predicated || self.varying() {
            return true;
        }
        if let Some(looping) = self.loops_open.last_mut() {
            looping.sampled = looping.sampled.saturating_add(1);
        }
        false
    }

    /// 番号 `number` の呼び出し (`dynamic` は p0 の条件) を直下の繰り返しと呼び出し先に覚える。
    ///
    /// # 契約
    /// - 後: 実行で決まる呼び出しなら呼び出し先も実行で決まる @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(in super::super) fn called_from(&mut self, number: u32, dynamic: bool) {
        let varying = dynamic || self.varying();
        if let Some(looping) = self.loops_open.last_mut() {
            looping.calls.push(number);
        }
        for label in &mut self.labels {
            if label.number == number {
                label.varying |= varying;
            }
        }
    }

    /// 直下の繰り返しの break。前に数えた命令の誤りがあれば真。
    ///
    /// # 契約
    /// - 拒む: 前の命令が二つ以上なら (何度報告するか測っていないので) `Err`
    /// - 後: 直下の繰り返しから呼んだ先も実行で決まる @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(in super::super) fn broken(&mut self) -> Result<bool, Moved> {
        let Some(looping) = self.loops_open.last_mut() else {
            return Ok(false);
        };
        looping.broke = true;
        let pending = std::mem::take(&mut looping.sampled);
        for label in &mut self.labels {
            if looping.calls.contains(&label.number) {
                label.varying = true;
            }
        }
        match pending {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Moved::Unmeasured),
        }
    }
}
