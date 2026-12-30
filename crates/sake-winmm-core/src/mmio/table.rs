//! プロセスの mmio の状態: 開いたファイルと据えた手続き。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::open::Handles;
use super::procs::Procedures;
use super::want::Device;
use super::{File, MmioCase};

#[cfg(test)]
mod tests;

/// 開いたファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opened {
    /// 状態。
    pub file: File,
    /// 中身を持つもの。
    pub device: Device,
}

/// HMMIO (ゲストが渡す番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hmmio(pub u32);

/// プロセスの mmio の状態。
#[derive(Debug, Default, Save)]
pub struct Mmio {
    /// 開いたファイル。
    open: BTreeMap<u32, Opened>,
    /// 据えた手続き。
    pub procedures: Procedures,
    /// 次の HMMIO (0 なら [`super::FIRST_MMIO`])。
    next: u32,
    /// mmio の関数を一度でも呼んだ (初めての呼び出しは最後のエラーを 0 にする。guest/mmiomem.golden の open、
    /// guest/mmiofirst.golden の plain)。
    used: bool,
    /// 空でない名前を一度でも大文字にした (初めては最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
    /// guest/mmiofirst.golden の upper、guest/mmioname.golden の ext.plus)。
    raised: bool,
}

impl Mmio {
    /// 呼び出しを一つ記す。プロセスで初めてなら真。
    ///
    /// # 契約
    /// - 後: 初めてのときだけ真 @test(prop_only_the_first_call_is_first) @test(sake::guests mmiofirst::the_default_host_matches_windows)
    #[must_use]
    pub const fn first_use(&mut self) -> bool {
        !core::mem::replace(&mut self.used, true)
    }

    /// 空でない名前を大文字にしたことを記す。初めてなら真。
    ///
    /// # 契約
    /// - 後: 初めてのときだけ真 @test(prop_only_the_first_call_is_first) @test(sake::guests mmioname::the_default_host_matches_windows)
    #[must_use]
    pub const fn first_raise(&mut self) -> bool {
        !core::mem::replace(&mut self.raised, true)
    }

    /// 番号 `handle` のファイル。
    ///
    /// # 契約
    /// - 拒む: 渡したことの無い番号 (Windows では読めない番地になりうる) は `UnopenedMmio`
    /// - 後: 開いていればそのファイル。NULL と閉じた番号は `None` @test(prop_handles_are_found_until_closed) @test(sake::guests mmiofile::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 渡したことの無い番号。
    pub fn opened(&self, Hmmio(handle): Hmmio) -> Result<Option<Opened>, MmioCase> {
        let found = self.open.get(&handle).copied();
        if found.is_none() && handle != 0 && !Handles(self.next).issued(handle) {
            return Err(MmioCase::UnopenedMmio);
        }
        Ok(found)
    }

    /// 次の HMMIO を取る。
    ///
    /// # 契約
    /// - 拒む: HMMIO の値を使い切れば `None`
    /// - 後: まだ渡していない番号 @test(prop_handles_are_found_until_closed)
    #[must_use]
    pub const fn issue(&mut self) -> Option<Hmmio> {
        match Handles(self.next).issue() {
            Some((handle, next)) => {
                self.next = next;
                Some(Hmmio(handle))
            }
            None => None,
        }
    }

    /// 番号 `handle` のファイルを置く。
    ///
    /// # 契約
    /// - 後: [`Mmio::opened`] がこのファイルを返す @test(prop_handles_are_found_until_closed)
    pub fn keep(&mut self, Hmmio(handle): Hmmio, opened: Opened) {
        self.open.insert(handle, opened);
    }

    /// 番号 `handle` のファイルを忘れる。
    ///
    /// # 契約
    /// - 後: 開いていない @test(prop_handles_are_found_until_closed)
    pub fn forget(&mut self, Hmmio(handle): Hmmio) {
        self.open.remove(&handle);
    }
}
