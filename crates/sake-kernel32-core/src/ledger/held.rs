//! 読み込んだ DLL の集まりについての問い。

use smallvec::SmallVec;

use super::classes::{CLASS_DLLS, ClassDll, MeasuredSet};
use super::{Ledger, forwarding, paths, together};

/// 互換層だけの DLL (sake の C のランタイムが呼ぶ口) の名前か。Windows に無いので、読み込んだ DLL に数えない。
///
/// # 契約
/// - 後: `sake` で始まれば真 @test(the_ledger_follows_the_model)
fn hosted(stem: &str) -> bool {
    stem.starts_with("sake")
}

impl Ledger {
    /// 読み込んだ表の DLL の名前。
    ///
    /// # 契約
    /// - 後: 読み込んだままで、互換層だけの DLL でない表の DLL と、名前を引き当てた回送の DLL ([`forwarding::Forwarding`]) の回送先の名前 (名前の順) @test(the_ledger_follows_the_model) @test(sake::guests loadfwd::the_default_host_matches_windows) @test(sake::guests procmods::the_default_host_matches_windows)
    #[must_use]
    pub fn loaded_stems(&self) -> SmallVec<[&str; 32]> {
        let mut out = SmallVec::new();
        for (loaded, row) in &self.rows {
            if row.held() && !hosted(loaded) {
                out.push(loaded.as_str());
                if row.resolved && let Some(known) = forwarding::found(loaded) {
                    out.push(known.brings);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 読み込んだ表の DLL のうち、互換層だけの DLL と、他にどの DLL が一緒に読み込まれるかを測った組 ([`paths::RESIDENT`]・[`paths::KEPT`]・[`together::TOGETHER`]) を除いたもの。
    ///
    /// # 契約
    /// - 後: 読み込んだままの、測っていない表の DLL の名前 (名前の順) @test(the_ledger_follows_the_model) @test(sake::guests richctl::the_default_host_matches_windows)
    #[must_use]
    pub fn unmeasured_loads(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for loaded in self.loaded_stems() {
            if !paths::measured_stem(loaded) && !together::measured(self, loaded) {
                out.push(loaded);
            }
        }
        out
    }

    /// 読み込んでいない名前の DLL `stem` が Windows でも無いと言えるか: 測っていない読み込んだ表の DLL が無いか、読み込んだ
    /// クラスだけの DLL ([`CLASS_DLLS`]) の使った組が、読み込んだ DLL を全て含み `stem` が読み込まれていなかった組なら真
    /// (guest/loadexw.golden の start.*・end.*、guest/richedit.golden と guest/richctl.golden の known)。
    ///
    /// # 契約
    /// - 後: 上のとおり @test(absence_needs_a_measured_set) @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests richctl::the_default_host_matches_windows)
    #[must_use]
    pub fn unloaded_is_absent(&self, stem: &str) -> bool {
        let unmeasured = self.unmeasured_loads();
        unmeasured.is_empty() || together::absent_after(&unmeasured, stem) || CLASS_DLLS.iter().any(|class| {
            self.class_set(class).is_some_and(|set| {
                set.absent.contains(&stem)
                    && unmeasured.iter().all(|loaded| *loaded == class.name || class.always_loads(loaded) || set.extra.contains(loaded) || set.imports.contains(loaded))
            })
        })
    }

    /// これから読み込む表の DLL `target` が、Windows で初めて読み込まれるか。
    ///
    /// # 契約
    /// - 拒む: 読み込んだ測っていない DLL が `target` を読み込んでいるかを測っていなければ `None`
    /// - 後: 読み込んだままなら偽。combase は、それを使う ole32 が読み込んであれば偽 (guest/winrtinit.golden)。どこからも読み込まれていないと測った組なら真 (guest/loadexw.golden) @test(absence_needs_a_measured_set) @test(sake::guests winrtinit::the_default_host_matches_windows)
    #[must_use]
    pub fn first_load_in_windows(&self, target: &str) -> Option<bool> {
        if self.loaded(target) || (target == "combase" && self.loaded("ole32")) {
            return Some(false);
        }
        self.unloaded_is_absent(target).then_some(true)
    }

    /// 読み込んだクラスだけの DLL ([`CLASS_DLLS`]) に、使った組で `stem` が読み込まれていなかったと測っていないものがあるか。
    ///
    /// # 契約
    /// - 後: 名前で読み込んだクラスだけの DLL があり、その使った組で `stem` が読み込まれていなかったのでなければ真。他のクラスだけの DLL が一緒に読み込んだもの (riched32 の riched20) は、読み込んだ方の組に任せる @test(absence_needs_a_measured_set) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests richwiz::the_default_host_matches_windows)
    #[must_use]
    pub fn class_dll_may_load(&self, stem: &str) -> bool {
        CLASS_DLLS.iter().any(|class| {
            self.loaded(class.name) && match self.class_set(class) {
                Some(set) => !set.absent.contains(&stem) && !self.loaded(stem),
                None => !CLASS_DLLS.iter().any(|other| other.always_loads(class.name) && self.class_set(other).is_some()),
            }
        })
    }

    /// 読み込んだクラスだけの DLL が、C のランタイムのゲストの DLL `stem` を読み込んでいるか ([`ClassDll::runtimes`])。
    ///
    /// # 契約
    /// - 後: 読み込んだクラスだけの DLL の後に読み込まれていた C のランタイムなら真 @test(absence_needs_a_measured_set)
    #[must_use]
    pub fn class_dll_runtime(&self, stem: &str) -> bool {
        CLASS_DLLS.iter().any(|class| self.loaded(class.name) && class.runtimes.contains(&stem))
    }

    /// 読み込んだクラスだけの DLL `class` を初めて読み込んだときに使った組。読み込んでいないか組を覚えていなければ `None`。
    fn class_set(&self, class: &ClassDll) -> Option<&'static MeasuredSet> {
        let row = self.rows.get(class.name).filter(|row| row.held())?;
        row.measured_set.and_then(|index| index.of(class))
    }

    /// 表の DLL `stem` が、読み込んだクラスだけの DLL ([`CLASS_DLLS`]) が数えた DLL か (riched32 の後の riched20 は読み込んで
    /// あるので、名前で読み込むと読み込んだ数を増やして同じハンドルを返す)。
    ///
    /// # 契約
    /// - 後: 読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::counts`]) で、読み込んであれば真 @test(class_dll_release_is_refused_only_where_unmeasured)
    #[must_use]
    pub fn class_companion(&self, stem: &str) -> bool {
        self.loaded(stem) && CLASS_DLLS.iter().any(|class| class.counts(stem) && self.loaded(class.name))
    }

    /// 表の DLL `stem` を一つ放すと、測っていない [`CLASS_DLLS`] の手放し (クラスだけの DLL を全て放すか、それが一緒に
    /// 読み込んだ DLL を放す) になるか。放さない DLL は、放しても読み込んだまま (GetModuleHandleA で見え続ける) なので測った通り。
    ///
    /// # 契約
    /// - 後: 放さないものでなく、クラスだけの DLL の最後の読み込みか、読み込んだクラスだけの DLL が数えうる DLL ([`ClassDll::counts`]) なら真 @test(class_dll_release_is_refused_only_where_unmeasured)
    pub(super) fn class_release_unmeasured(&self, stem: &str) -> bool {
        let loads = match self.rows.get(stem) {
            Some(row) if row.pinned => return false,
            Some(row) => row.loads,
            None => 0,
        };
        CLASS_DLLS.iter().any(|class| (class.name == stem && loads == 1) || (class.counts(stem) && self.loaded(class.name)))
    }
}
