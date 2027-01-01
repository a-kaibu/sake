//! メモリの量の報告。


/// 主記憶の使い方。量はバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    /// 全ての主記憶。
    pub total: u64,
    /// 空いた主記憶。
    pub free: u64,
    /// 分け合っている主記憶 (tmpfs と共有の対応づけ)。
    pub shared: u64,
    /// プロセスが置いている、分け合わない内容。
    pub private: u64,
    /// プロセスが置いている、共有の対応づけの内容。
    pub mapped: u64,
    /// 約束した量 (書ける対応づけと共有の対応づけの大きさ)。
    pub committed: u64,
    /// メモリに固定した量。固定した内容は、追い出せない側に数える。
    pub locked: u64,
}

impl Usage {
    /// `/proc/meminfo`。スワップ、ブロックの装置の蓄え、カーネル自身の使う量は持たない。
    ///
    /// # 契約
    /// - 後: 一行は名前と右に寄せた KiB の数。空きはそのまま使える量 @test(sake-linux-core system::tests::the_texts_can_be_read_back)
    #[must_use]
    pub fn meminfo(&self) -> Vec<u8> {
        let resident = self.private.saturating_add(self.mapped);
        let lines = [
            ("MemTotal", self.total),
            ("MemFree", self.free),
            ("MemAvailable", self.free),
            ("Buffers", 0),
            ("Cached", self.shared),
            ("SwapCached", 0),
            ("Active", resident.saturating_sub(self.locked)),
            ("Inactive", 0),
            ("Active(anon)", resident.saturating_sub(self.locked)),
            ("Inactive(anon)", 0),
            ("Active(file)", 0),
            ("Inactive(file)", 0),
            ("Unevictable", self.locked),
            ("Mlocked", self.locked),
            ("SwapTotal", 0),
            ("SwapFree", 0),
            ("Dirty", 0),
            ("Writeback", 0),
            ("AnonPages", self.private),
            ("Mapped", self.mapped),
            ("Shmem", self.shared),
            ("KReclaimable", 0),
            ("Slab", 0),
            ("SReclaimable", 0),
            ("SUnreclaim", 0),
            ("KernelStack", 0),
            ("PageTables", 0),
            ("CommitLimit", self.total / 2),
            ("Committed_AS", self.committed),
        ];
        let mut text = String::new();
        for (name, bytes) in lines {
            let label = format!("{name}:");
            text.push_str(&format!("{label:<16}{:>8} kB\n", bytes / 1024));
        }
        text.into_bytes()
    }
}
