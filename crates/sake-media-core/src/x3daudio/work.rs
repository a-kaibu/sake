//! 一つの計算の間、ゲストのメモリの読み書きと、起きた旗を集める。

use core::cmp::Ordering;

use sake_float::x87::HugeAngle;
use sake_float::{Floats, Raised, Single};
use sake_winapi::word::Word;

use super::build::Build;
use super::calculate::Arguments;

/// 計算が読み書きするメモリ。
pub trait Memory {
    /// 触れられないときの理由。
    type Fault;

    /// 番地 `at` からの `N` 語。
    ///
    /// # Errors
    /// 読めない。
    fn read<const N: usize>(&mut self, at: u32) -> Result<[u32; N], Self::Fault>;

    /// 番地 `at` に語を書く。
    ///
    /// # Errors
    /// 書けない。
    fn write(&mut self, at: u32, word: u32) -> Result<(), Self::Fault>;
}

/// 計算の途中で止まる理由。
#[derive(Debug, PartialEq, Eq)]
pub enum Stop<F> {
    /// メモリに触れられない。
    Memory(F),
    /// x64 のプログラムの番地の欄が、ゲストの持たない 4 GiB より上を指している。
    Far,
    /// x64 の DLL が、ゲストの持たない遠い番地に書こうとする。中身は行列の番地の下の 32 ビット。
    Outside(u32),
    /// 範囲の外の角。
    Angle(HugeAngle),
}

impl<F> From<HugeAngle> for Stop<F> {
    fn from(angle: HugeAngle) -> Stop<F> {
        Stop::Angle(angle)
    }
}

/// 途中で止まりうる計算の結果。
pub(super) type Step<M, T> = Result<T, Stop<<M as Memory>::Fault>>;

/// X3DAudioCalculate: 作り `build` の DLL が環境 `floats` で、`memory` の構造体 `asked` を読んで答えを書く。
/// 返す旗は、止まった場合も含めて計算が起こした例外の旗。
///
/// # 契約
/// - 後: 頼まれた欄だけを書いた @test(only_the_asked_fields_are_written) @test(a_fault_stops_the_calculation)
/// - 失敗: 変えうる memory — 前の欄を書いた後で止まる
pub fn calculate<M: Memory>(memory: &mut M, build: Build, floats: Floats, asked: Arguments) -> (Result<(), Stop<M::Fault>>, Raised) {
    let mut work = Work { memory, build, floats, width: asked.width, seen: Raised::default() };
    let done = work.calculate(asked);
    (done, work.seen)
}

/// 一つの計算。
pub(super) struct Work<'m, M: Memory> {
    /// 読み書きするメモリ。
    memory: &'m mut M,
    /// DLL の作り。
    pub(super) build: Build,
    /// プログラムの番地の幅。
    pub(super) width: Word,
    /// 計算の環境。
    pub(super) floats: Floats,
    /// 書いた値と比較が起こした旗。
    seen: Raised,
}

impl<M: Memory> Work<'_, M> {
    /// 旗 `raised` を集める。
    pub(super) const fn note(&mut self, raised: Raised) {
        self.seen = self.seen.with(raised);
    }

    /// 番地 `at` の値。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に在る語 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    pub(super) fn read<const N: usize>(&mut self, at: u32) -> Step<M, [u32; N]> {
        self.memory.read(at).map_err(Stop::Memory)
    }

    /// 番地 `at` の番地の欄。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation。x64 の欄が 4 GiB より上を指せば `Stop::Far`
    /// - 後: 番地の下の 32 ビット @test(sake::guests x64x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    pub(super) fn pointer(&mut self, at: u32) -> Step<M, u32> {
        match self.width {
            Word::Narrow => {
                let [word] = self.read(at)?;
                Ok(word)
            }
            Word::Wide => match self.read(at)? {
                [low, 0] => Ok(low),
                [_, _] => Err(Stop::Far),
            },
        }
    }

    /// 番地 `at` の単精度の値。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に在る値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<M, Single>)]
    pub(super) fn value(&mut self, at: u32) -> Step<M, Single> {
        let [word] = self.read(at)?;
        Ok(self.floats.single(word))
    }

    /// 番地 `at` に値を書き、その旗を集める。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に値のビットが在る @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<M, ()>)]
    pub(super) fn write(&mut self, at: u32, value: Single) -> Step<M, ()> {
        self.note(Raised::of(&[value]));
        self.memory.write(at, value.bits()).map_err(Stop::Memory)
    }

    /// 番地 `at` の値に `factor` を掛ける。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に積が在る @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<M, ()>)]
    pub(super) fn scale(&mut self, at: u32, factor: Single) -> Step<M, ()> {
        let value = self.value(at)?;
        self.write(at, factor * value)
    }

    /// 番地 `at` の値に `term` を足す。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に和が在る @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<M, ()>)]
    pub(super) fn add(&mut self, at: u32, term: Single) -> Step<M, ()> {
        let value = self.value(at)?;
        self.write(at, term + value)
    }

    /// `one` が `other` より大きいか (COMISS と JA)。旗を集める。
    ///
    /// # 契約
    /// - 後: 大きいときだけ真。NaN なら偽 @test(sake::guests x3dplace::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn above(&mut self, one: Single, other: Single) -> bool {
        self.order(one, other) == Some(Ordering::Greater)
    }

    /// `one` が `other` 以上か (COMISS と JAE)。旗を集める。
    ///
    /// # 契約
    /// - 後: 大きいか等しいときだけ真。NaN なら偽 @test(sake::guests x3dplace::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn reaches(&mut self, one: Single, other: Single) -> bool {
        let order = self.order(one, other);
        matches!(order, Some(Ordering::Greater | Ordering::Equal))
    }

    /// 二つの値が等しいか。旗を集める。
    ///
    /// # 契約
    /// - 後: 等しいときだけ真。NaN なら偽 @test(sake::guests x3dscene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn equals(&mut self, one: Single, other: Single) -> bool {
        self.order(one, other) == Some(Ordering::Equal)
    }

    /// 二つの値の大小。旗を集める。
    ///
    /// # 契約
    /// - 拒む: NaN なら `None`
    /// - 後: 大小 @test(sake::guests x3dplace::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> Option<Ordering>)]
    fn order(&mut self, one: Single, other: Single) -> Option<Ordering> {
        let (order, raised) = one.order(other);
        self.note(raised);
        order
    }
}
