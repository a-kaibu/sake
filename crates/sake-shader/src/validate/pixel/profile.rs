//! ピクセルシェーダーの版で違う値と決まり。

use super::*;

/// ピクセルシェーダーの版。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Profile {
    /// ps_2_0。
    #[default]
    Two,
    /// ps_2_x (流れの命令と述語と標本は `extended` が見る)。
    Extended,
}

impl Profile {
    /// 一時レジスタの最後の番号。
    ///
    /// # 契約
    /// - 後: ps_2_x は 31、ps_2_0 は 11 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn last_temp(self) -> u32 {
        match self {
            Profile::Two => 11,
            Profile::Extended => 31,
        }
    }

    /// 誤りの文に出る版の名前。
    ///
    /// # 契約
    /// - 後: 版の名前 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn target(self) -> &'static str {
        match self {
            Profile::Two => "ps_2_0",
            Profile::Extended => "ps_2_x",
        }
    }

    /// 使える算術の命令の枠。
    ///
    /// # 契約
    /// - 後: ps_2_x は 512、ps_2_0 は 64 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn most_arithmetic(self) -> u32 {
        match self {
            Profile::Two => 64,
            Profile::Extended => 512,
        }
    }
}

/// 深さ (oDepth) へ書く決まり。
///
/// # 契約
/// - 拒む: 一つの成分を並べた元の mov で全ての成分を書く形でなければ `None`
/// - 後: 誤りは無い @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
pub(super) fn write_depth(opcode: u32, target: Target, sources: &[Source]) -> Option<Vec<Fault>> {
    let scalar = opcode == MOV && target.register.index == 0 && target.mask == 15 && !target.saturate;
    (scalar && sources.iter().all(Source::replicated)).then(Vec::new)
}
