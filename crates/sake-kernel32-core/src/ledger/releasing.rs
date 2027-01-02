//! 名前を引き当てたときと、放したときの、台帳の変わり方と最後のエラー。

use super::deeds::Deeds;
use super::paths::named_dll;
use super::{Ledger, forwarding};
use crate::cases::Kernel32Case;
use crate::error::WinError;

/// 関数を作る DLL のうち、(回送の DLL と一緒でも) 読み込まれていないものになると最後のエラーが変わる DLL と、その値 (guest/loadfwd.golden の free の行)。
const UNLOADED: (&str, WinError) = ("xaudio2_9", WinError::SUCCESS);

/// 関数を作る DLL のうち、自分の読み込みを全て放したときに最後のエラーが変わる DLL と、その値 (crypt32 は guest/cryptload.golden の
/// free.last、imagehlp と msdmo は guest/smallload.golden)。他の DLL と一緒に放されるときは変えない (guest/dynamic.golden の ddraw の行)。
const RELEASED: [(&str, WinError); 3] =
    [("crypt32", WinError::INVALID_HANDLE), ("imagehlp", WinError::SUCCESS), ("msdmo", WinError::SUCCESS)];

/// 表の DLL を一つ放した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// 読み込んでいなかった。
    Missing,
    /// 数を減らし、まだ読み込んだまま。
    Held,
    /// 読み込んでいないものになった。`left` は最後のエラーに書く値 (変えないなら `None`)。
    Gone {
        /// 終わりの関数が残す最後のエラー。
        left: Option<WinError>,
    },
}

/// 読み込んだ数 `loads` の表の DLL を一つ放した後の数。
///
/// # 契約
/// - 拒む: 読み込んでいない (数が 0 で、放さないものでもない) なら `None`
/// - 後: 数を一つ減らす。放さない DLL の数は 0 より下がらない @kani(release_counts_down)
pub(super) const fn after_release(loads: u32, pinned: bool) -> Option<u32> {
    if loads == 0 && !pinned { None } else { Some(loads.saturating_sub(1)) }
}

impl Ledger {
    /// 表の DLL `stem` の読み込んだ数を一つ減らす。`deeds` はした動作。
    ///
    /// # 契約
    /// - 拒む: 測っていないクラスだけの DLL の手放しと、他の DLL が一緒に読み込んだだけの DLL の手放しは、その使い方で何も変えない
    /// - 後: 放さない DLL は読み込んだまま、他は数を一つ減らし、0 になれば読み込んでいないものになる @test(the_ledger_follows_the_model) @test(class_dll_release_is_refused_only_where_unmeasured) @test(sake::guests loadfwd::the_default_host_matches_windows) @test(sake::guests smallload::the_default_host_matches_windows)
    pub fn release(&mut self, stem: &str, deeds: Deeds) -> Result<Released, Kernel32Case> {
        if self.class_release_unmeasured(stem) {
            return Err(Kernel32Case::ClassDllRelease);
        }
        if !self.loaded(stem) && self.after(deeds).companion(stem) {
            return Err(Kernel32Case::CompanionRelease);
        }
        let watched = self.after(deeds).has(UNLOADED.0);
        let Some(row) = self.rows.get_mut(stem) else { return Ok(Released::Missing) };
        let Some(loads) = after_release(row.loads, row.pinned) else { return Ok(Released::Missing) };
        row.loads = loads;
        if row.held() {
            return Ok(Released::Held);
        }
        row.resolved = false;
        if watched && !self.after(deeds).has(UNLOADED.0) {
            return Ok(Released::Gone { left: Some(UNLOADED.1) });
        }
        let own = RELEASED.iter().find(|(dll, _)| *dll == stem).map(|(_, error)| *error);
        Ok(Released::Gone { left: named_dll(stem).and_then(|dll| dll.released).or(own) })
    }

    /// 読み込んだ表の DLL `stem` の名前を引き当てたことを覚え、回送の DLL の最初なら回送先を読み込んだ後の状態にする。
    ///
    /// # 契約
    /// - 後: 回送の DLL の最初の名前で、回送先が読み込まれていなかったなら、最後のエラーに書く値。他は `None` @test(a_forwarding_brings_its_target_once) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
    pub fn resolve(&mut self, stem: &str, deeds: Deeds) -> Option<WinError> {
        let brought = forwarding::found(stem).filter(|known| !self.after(deeds).has(known.brings)).map(|known| known.left);
        let row = self.rows.get_mut(stem)?;
        if core::mem::replace(&mut row.resolved, true) {
            return None;
        }
        forwarding::keep(self, stem);
        brought
    }
}
