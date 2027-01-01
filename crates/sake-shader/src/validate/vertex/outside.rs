//! 2.x の検査が外から使う操作。

use super::*;

impl Vertex {
    /// 宣言と定義でない命令があったことにする。
    ///
    /// # 契約
    /// - 後: 後の宣言は誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn begin(&mut self) {
        self.body = true;
    }

    /// 使った命令の枠を `slots` 増やす。
    ///
    /// # 契約
    /// - 後: 枠の数が増える @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn cost(&mut self, slots: u32) {
        self.slots = self.slots.saturating_add(slots);
    }

    /// 使った命令の枠。
    ///
    /// # 契約
    /// - 後: 数えた枠 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn slots(&self) -> u32 {
        self.slots
    }

    /// 流れの命令と setp の元の決まり。
    ///
    /// # 契約
    /// - 拒む: 読みの決まりを持たない元なら `None`
    /// - 後: 口の数の誤りと、読みの誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) fn flow_reads(&self, sources: &[Source]) -> Option<Vec<Vec<Fault>>> {
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, at, Reads::Same, 15)?);
        }
        Some(vec![self.ports(sources)?, reads])
    }
}
