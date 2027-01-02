//! 関数を作らず、読み込みとウィンドウのクラスだけを作る DLL の測った組。

use sake_save::Save;

mod measured;
pub use measured::CLASS_DLLS;

/// 関数を作らず、読み込みとウィンドウのクラスだけを作る DLL と、それを読み込んだ後に Windows 実機で読み込まれていた DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassDll {
    /// DLL の名前 (".dll" を外した小文字)。
    pub name: &'static str,
    /// 読み込んだ後に、どの測った組でも (一緒に読み込まれて、または初めから) 読み込まれていた DLL の並び。
    pub loads: &'static [&'static [&'static str]],
    /// 読み込んだ後に読み込まれていた、sake では C のランタイムのゲストの DLL (後から読み込めないので、読み込んでいなければ
    /// GetModuleHandle は答えない)。
    pub runtimes: &'static [&'static str],
    /// 測った組。
    pub sets: &'static [MeasuredSet],
}

/// クラスだけの DLL を読み込んだ後を測った一つの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasuredSet {
    /// 測ったゲスト (guest/<名前>.golden)。
    pub guest: &'static str,
    /// 読み込んだ後に読み込まれていた DLL を書いた golden の行の始まり。
    pub line: &'static str,
    /// 読み込む前に読み込まれていた、他にどの DLL が一緒に読み込まれるかを測っていない表の DLL (ゲストが import した DLL)。
    /// 読み込む前の互換層のその集まりがこれと同じときだけ、この組を使う。
    pub imports: &'static [&'static str],
    /// [`ClassDll::loads`] の他に、読み込んだ後に読み込まれていた DLL。
    pub extra: &'static [&'static str],
    /// 読み込んだ後に読み込まれていなかった DLL。
    pub absent: &'static [&'static str],
}

impl ClassDll {
    /// 読み込むと、どの測った組でも `stem` が (一緒に、または初めから) 読み込まれていたか。
    ///
    /// # 契約
    /// - 後: [`ClassDll::loads`] のどれかの並びにあれば真 @test(class_dll_sets_match_their_goldens)
    #[must_use]
    pub(super) fn always_loads(&self, stem: &str) -> bool {
        self.loads.iter().any(|stems| stems.contains(&stem))
    }

    /// 読み込むと、`stem` の読み込んだ数も増えうるか。
    ///
    /// # 契約
    /// - 後: [`ClassDll::always_loads`] か、どれかの組の [`MeasuredSet::extra`] にあれば真 @test(class_dll_release_is_refused_only_where_unmeasured)
    #[must_use]
    pub(super) fn counts(&self, stem: &str) -> bool {
        self.always_loads(stem) || self.sets.iter().any(|set| set.extra.contains(&stem))
    }
}

/// クラスだけの DLL の測った組 ([`ClassDll::sets`]) の位置。表の DLL の状態 (`Row`) の詰め物に収まるように
/// 1 バイトで持つ (起動のときに作る表の大きさを増やさない)。組の数が 256 以下であることは [`CLASS_DLLS`] の後の定数の検査が確かめる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct SetIndex(u8);

impl SetIndex {
    /// `at` 番の組。番号が 1 バイトに入らなければ `None`。
    #[must_use]
    pub fn at(at: usize) -> Option<Self> {
        u8::try_from(at).ok().map(Self)
    }

    /// クラスだけの DLL `class` のこの位置の組。
    ///
    /// # 契約
    /// - 拒む: `class` の組の数を超える位置なら `None`
    /// - 後: その位置の組 @test(class_dll_sets_match_their_goldens)
    #[must_use]
    pub(super) fn of(self, class: &ClassDll) -> Option<&'static MeasuredSet> {
        class.sets.get(usize::from(self.0))
    }
}

/// どのクラスだけの DLL の組の数も [`SetIndex`] に収まる。
const _: () = {
    let mut rest: &[ClassDll] = &CLASS_DLLS;
    while let Some((class, after)) = rest.split_first() {
        assert!(class.sets.len() <= 256, "測った組の数が SetIndex (u8) に収まらない");
        rest = after;
    }
};

/// 読み込む前の測っていない表の DLL `unmeasured` (名前の順) と同じ集まりを import した、クラスだけの DLL `class` の測った組の位置。
///
/// # 契約
/// - 拒む: 同じ集まりの組が無ければ `None`
/// - 後: 組の `imports` が `unmeasured` と同じ集まりならその位置 @test(class_dll_sets_match_their_goldens)
#[must_use]
pub(super) fn matching_set(class: &ClassDll, unmeasured: &[&str]) -> Option<SetIndex> {
    let index = class.sets.iter().position(|set| set.imports.len() == unmeasured.len() && unmeasured.iter().all(|loaded| set.imports.contains(loaded)))?;
    SetIndex::at(index)
}

#[cfg(test)]
mod tests;
