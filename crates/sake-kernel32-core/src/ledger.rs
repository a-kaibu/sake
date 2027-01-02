//! 読み込んだ表の DLL の台帳。
//!
//! 互換層が関数の表で作る DLL はゲストのメモリに像が無いので、読み込んだ数・放さない印・Windows が覚えているパスをここで持つ。何が一緒に
//! 読み込まれるか、名前がどの DLL へ行くか、放すと何が残るかの決まりは下の各部が持ち、台帳の変わり方はこのファイルの方法だけが決める。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hinstance;

use crate::cases::Kernel32Case;

pub mod classes;
pub mod closures;
pub mod deeds;
pub mod forwarding;
pub mod left;
pub mod names;
pub mod naming;
pub mod paths;
pub mod present;
pub mod releasing;
pub mod routes;
pub mod together;

mod held;

use classes::{CLASS_DLLS, SetIndex, matching_set};
use paths::{KEPT, RESIDENT, brings_user32};

/// 表の DLL 一つの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
struct Row {
    /// 置いたページ (ハンドル)。まだ置いていなければ `None`。
    base: Option<u32>,
    /// import に書かれたか、一度読み込むと放さない DLL (プロセスの終わりまで読み込んだまま)。
    pinned: bool,
    /// 名前を GetProcAddress で一度でも引き当てたか ([`forwarding::FORWARDING`] の DLL の最初だけ最後のエラーが変わる)。
    resolved: bool,
    /// `LoadLibraryA` の数から `FreeLibrary` の数を引いた数。
    loads: u32,
    /// Windows が覚えている DLL のパス (GetModuleFileNameA が書くもの)。読み込むたびに、その読み込み方で決まる。
    /// import に書かれた DLL は測っていないので `None`。
    path: Option<String>,
    /// クラスだけの DLL ([`CLASS_DLLS`]) を初めて読み込んだときに使った測った組の位置。
    measured_set: Option<SetIndex>,
}

impl Row {
    /// import に書かれたか、読み込んだ数が残っているか。
    const fn held(&self) -> bool {
        self.pinned || self.loads != 0
    }
}

/// 測った組の位置の無い [`Row`] の欄 (base・pinned・loads・path) を並べた形。大きさを比べるためだけに使う。
type RowWithoutSet = (Option<u32>, bool, u32, Option<String>);

// 台帳の行は起動のときから並ぶので、大きくすると全ての実行の確保が増える (bench の起動の alloc_bytes)。測った組の位置は詰め物に収める
// (どのポインタの幅でも、位置の無い形と同じ大きさ)。
const _: () = assert!(core::mem::size_of::<Row>() == core::mem::size_of::<RowWithoutSet>(), "Row の測った組の位置が詰め物に収まらない (起動の確保が増える)");

/// 読み込んだ表の DLL の台帳: ".dll" を外した小文字の名前から状態へ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ledger {
    /// 名前から状態へ。一度でも読み込んだ DLL の行は、放した後も残る (ハンドルが変わらない)。
    rows: BTreeMap<String, Row>,
}

impl Default for Ledger {
    /// プロセスの初めの台帳: どのプロセスにも読み込まれている DLL ([`RESIDENT`]) を、終わりまで放さないものとして持つ。
    fn default() -> Self {
        let mut ledger = Ledger { rows: BTreeMap::new() };
        for (stem, path) in RESIDENT {
            ledger.pin(stem, Some(path));
        }
        ledger
    }
}

impl Ledger {
    /// DLL `stem` を放さないものにする。読み込まれていなかったなら、覚えるパスを `path` にする (測っていなければ `None` で、変えない)。
    fn pin(&mut self, stem: &str, path: Option<&str>) {
        let row = self.rows.entry(stem.to_owned()).or_default();
        if !row.held() && let Some(path) = path {
            row.path = Some(path.to_owned());
        }
        row.pinned = true;
    }

    /// user32 と、それと一緒に読み込まれる gdi32 を、読み込んだまま放さないものにする ([`KEPT`]。他の DLL と一緒に読み込まれたときのパスは
    /// 測っていないので、初めてならパスを持たない)。
    fn keep_user32(&mut self) {
        for (kept, companion, _) in KEPT {
            self.pin(kept, None);
            self.pin(companion, None);
        }
    }

    /// DLL `stem` を読み込むと、放しても残る DLL を放さないものにする。
    fn bring(&mut self, stem: &str) {
        for (kept, companion, path) in KEPT {
            if kept == stem {
                self.pin(companion, Some(path));
            }
        }
        if brings_user32(stem) {
            self.keep_user32();
        }
        together::keep_stays(self, stem);
    }

    /// import に書かれた表の DLL `stem` を覚える。Windows は import した DLL を全て読み込むので、関数が一つも無くても読み込んだものになる
    /// (guest/delphiapp.golden の module.comctl32・module.ole32)。
    ///
    /// # 契約
    /// - 後: `stem` と、それを読み込むと残る DLL ([`KEPT`]・[`brings_user32`]・[`together::keep_stays`]・[`forwarding::keep`]) は放さない読み込んだものになる @test(the_ledger_follows_the_model)
    pub fn import(&mut self, stem: &str, spelled: &str) {
        self.bring(stem);
        forwarding::keep(self, stem);
        self.pin(stem, paths::imported(spelled));
        if let Some(row) = self.rows.get_mut(stem) {
            row.resolved = true;
        }
    }

    /// 表の DLL `stem` を import したか読み込んだままか。
    ///
    /// # 契約
    /// - 後: 放さないものか読み込んだ数が 0 でなければ真 @test(the_ledger_follows_the_model)
    #[must_use]
    pub fn loaded(&self, stem: &str) -> bool {
        self.rows.get(stem).is_some_and(Row::held)
    }

    /// 表の DLL `stem` が、プロセスの終わりまで放さないものか。
    ///
    /// # 契約
    /// - 後: import に書かれたか、一度読み込むと放さない DLL なら真 @test(the_ledger_follows_the_model)
    #[must_use]
    pub fn pinned(&self, stem: &str) -> bool {
        self.rows.get(stem).is_some_and(|row| row.pinned)
    }

    /// 表の DLL `stem` を一度でも読み込んだか、ページを置いたか。
    ///
    /// # 契約
    /// - 後: 放した後も真 @test(the_ledger_follows_the_model)
    #[must_use]
    pub fn known(&self, stem: &str) -> bool {
        self.rows.contains_key(stem)
    }

    /// 表の DLL `stem` のハンドルとして置いたページ。
    ///
    /// # 契約
    /// - 拒む: まだ置いていなければ `None`
    /// - 後: [`Ledger::place`] で置いたもの @test(the_ledger_follows_the_model)
    #[must_use]
    pub fn page(&self, stem: &str) -> Option<Hinstance> {
        self.rows.get(stem)?.base.map(Hinstance)
    }

    /// 表の DLL `stem` のハンドルを、置いたページ `page` にする (読み込んだ数は変えない)。
    ///
    /// # 契約
    /// - 後: [`Ledger::page`] が `page` になる @test(the_ledger_follows_the_model)
    pub fn place(&mut self, stem: &str, page: Hinstance) {
        self.rows.entry(stem.to_owned()).or_default().base = Some(page.0);
    }

    /// ハンドル `base` の表の DLL の名前と状態。
    fn at(&self, base: Hinstance) -> Option<(&str, &Row)> {
        self.rows.iter().find(|(_, row)| row.base == Some(base.0)).map(|(stem, row)| (stem.as_str(), row))
    }

    /// ハンドル `base` の表の DLL の名前。
    ///
    /// # 契約
    /// - 拒む: `base` にページを置いた表の DLL が無ければ `None`
    /// - 後: その名前 @test(the_ledger_follows_the_model)
    #[must_use]
    pub fn named(&self, base: Hinstance) -> Option<&str> {
        self.at(base).map(|(stem, _)| stem)
    }

    /// 表の DLL `stem` を読み込んだ数を一つ増やす。読み込んでいなかったなら、Windows が覚えるパスを `path` にし、放しても残る DLL を放さない
    /// ものにし、[`CLASS_DLLS`] の DLL ならどの組でも読み込まれる DLL と、合う測った組でその後に読み込まれていた DLL の数も一つずつ増やす
    /// (そのパスは測っていない)。
    ///
    /// # 契約
    /// - 拒む: 数があふれるか、読み込んでいなかったのにパスが `None` (測っていない読み込み方) なら、その使い方で何も変えない
    /// - 後: 読み込んだ数が一つ増える @test(the_ledger_follows_the_model) @test(a_refused_count_changes_nothing)
    pub fn count(&mut self, stem: &str, path: Option<String>) -> Result<(), Kernel32Case> {
        let more = |ledger: &Ledger, stem: &str| match ledger.rows.get(stem) {
            Some(row) => row.loads.checked_add(1).ok_or(Kernel32Case::LoadCountOverflow),
            None => Ok(1),
        };
        let fresh = !self.loaded(stem);
        let loads = more(self, stem)?;
        if fresh && path.is_none() {
            return Err(Kernel32Case::ApisetHostPathUnmeasured);
        }
        // 読み込む前の測っていない DLL の集まりと同じ import の組が無ければ、他に読み込まれる DLL を問われたときに断る
        // (Ledger::class_dll_may_load)。
        let mut companions = Vec::new();
        let mut measured_set = None;
        if fresh && let Some(class) = CLASS_DLLS.iter().find(|class| class.name == stem) {
            measured_set = matching_set(class, &self.unmeasured_loads());
            let extra: &[&str] = match measured_set.and_then(|index| index.of(class)) {
                Some(set) => set.extra,
                None => &[],
            };
            for &companion in class.loads.iter().copied().flatten().chain(extra) {
                companions.push((companion, more(self, companion)?));
            }
        }
        for (companion, loads) in companions {
            self.rows.entry(companion.to_owned()).or_default().loads = loads;
        }
        let row = self.rows.entry(stem.to_owned()).or_default();
        row.loads = loads;
        if !fresh {
            return Ok(());
        }
        row.path = path;
        row.measured_set = measured_set;
        row.pinned |= KEPT.iter().any(|(kept, _, _)| *kept == stem);
        self.bring(stem);
        Ok(())
    }

    /// 放さない表の DLL の名前。
    ///
    /// # 契約
    /// - 後: [`Ledger::pinned`] が真の名前の全て (名前の順) @test(imports_of_a_guest_dll_can_be_dropped)
    #[must_use]
    pub fn imported(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (stem, row) in &self.rows {
            if row.pinned {
                out.push(stem.clone());
            }
        }
        out
    }

    /// 実行中の読み込みで新しく放さないものとなった (`before` に無い) 表の DLL を、放せる数に変える ([`KEPT`] の DLL は放さない)。
    ///
    /// # 契約
    /// - 後: 数に変えた表の DLL の名前 (それぞれ読み込んだ数が一つ増える) @test(imports_of_a_guest_dll_can_be_dropped)
    pub fn release_imports(&mut self, before: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for (stem, row) in &mut self.rows {
            let kept = KEPT.iter().any(|(kept, companion, _)| kept == stem || companion == stem);
            if row.pinned && !kept && !before.contains(stem) {
                row.pinned = false;
                row.loads = row.loads.saturating_add(1);
                out.push(stem.clone());
            }
        }
        out
    }

    /// [`Ledger::release_imports`] で数に変えた表の DLL を一つずつ放す。
    ///
    /// # 契約
    /// - 後: `stems` のそれぞれの読み込んだ数が一つ減る (0 より下がらない) @test(imports_of_a_guest_dll_can_be_dropped)
    pub fn drop_loads(&mut self, stems: &[String]) {
        for stem in stems {
            if let Some(row) = self.rows.get_mut(stem) {
                row.loads = row.loads.saturating_sub(1);
            }
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
