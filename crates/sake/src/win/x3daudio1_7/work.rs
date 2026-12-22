//! 一つの計算の間、ゲストのメモリの読み書きと、起きた旗を集める。

use core::cmp::Ordering;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::Layout;
use crate::win::api::unsupported;
use crate::win::cases::X3daudioCase;
use crate::win::ctx::{Ctx, DllState};
use crate::win::float::x87::HugeAngle;
use crate::win::float::{Floats, Raised, Single};

use super::build::Build;

/// 計算の途中で止まる理由。
pub(super) enum Stop {
    /// 実行を終える。
    End(End),
    /// 触れられない番地の例外。
    Raise(Reply),
    /// 範囲の外の角。
    Angle(HugeAngle),
}

impl From<End> for Stop {
    fn from(end: End) -> Stop {
        Stop::End(end)
    }
}

impl From<HugeAngle> for Stop {
    fn from(angle: HugeAngle) -> Stop {
        Stop::Angle(angle)
    }
}

/// 途中で止まりうる計算の結果。
pub(super) type Step<T> = Result<T, Stop>;

impl Stop {
    /// 関数 `api` の答え。
    ///
    /// # 契約
    /// - 拒む: 実行を終えるか、範囲の外の角なら `End`
    /// - 後: 触れられない番地の例外の答え @test(sake::guests x3dscene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Stop, &str) -> Result<Reply, End>)]
    pub(super) fn reply(self, api: &'static str) -> Result<Reply, End> {
        match self {
            Stop::End(end) => Err(end),
            Stop::Raise(reply) => Ok(reply),
            Stop::Angle(HugeAngle) => Err(unsupported(api, X3daudioCase::HugeAngle)),
        }
    }
}

/// 一つの計算。
pub(super) struct Work<'c, 'w, 'e, D: DllState> {
    /// 呼び出しの文脈。
    ctx: &'c mut Ctx<'w, 'e, D>,
    /// DLL の作り。
    pub(super) build: Build,
    /// 計算の環境。
    pub(super) floats: Floats,
    /// 書いた値と比較が起こした旗。
    seen: Raised,
}

impl<'c, 'w, 'e, D: DllState> Work<'c, 'w, 'e, D> {
    /// 作り `build` の DLL の、環境 `floats` での計算。
    ///
    /// # 契約
    /// - 後: 旗の無い計算
    /// - 変える: ctx
    pub(super) fn new(ctx: &'c mut Ctx<'w, 'e, D>, build: Build, floats: Floats) -> Self {
        Work { ctx, build, floats, seen: Raised::default() }
    }

    /// 集めた旗。
    ///
    /// # 契約
    /// - 後: [`Work::note`] と [`Work::write`] に渡った旗を全て合わせたもの
    pub(super) const fn seen(&self) -> Raised {
        self.seen
    }

    /// 旗 `raised` を集める。
    ///
    /// # 契約
    /// - 後: 集めた旗に `raised` を足した
    /// - 変える: self.seen
    pub(super) const fn note(&mut self, raised: Raised) {
        self.seen = self.seen.with(raised);
    }

    /// 番地 `at` の値。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に在る語 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<T>)]
    pub(super) fn read<T: Layout>(&mut self, at: u32) -> Step<T> {
        self.ctx.read_or_raise(Va::new(at))?.map_err(Stop::Raise)
    }

    /// 番地 `at` の単精度の値。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に在る値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<Single>)]
    pub(super) fn value(&mut self, at: u32) -> Step<Single> {
        Ok(self.floats.single(self.read(at)?))
    }

    /// 番地 `at` に値を書き、その旗を集める。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に値のビットが在る @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<()>)]
    pub(super) fn write(&mut self, at: u32, value: Single) -> Step<()> {
        self.note(Raised::of(&[value]));
        self.ctx.write_or_raise(Va::new(at), &value.bits().to_le_bytes())?.map_err(Stop::Raise)
    }

    /// 番地 `at` の値に `factor` を掛ける。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に積が在る @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<()>)]
    pub(super) fn scale(&mut self, at: u32, factor: Single) -> Step<()> {
        let value = self.value(at)?;
        self.write(at, factor * value)
    }

    /// 番地 `at` の値に `term` を足す。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation
    /// - 後: 番地に和が在る @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32, Single) -> Step<()>)]
    pub(super) fn add(&mut self, at: u32, term: Single) -> Step<()> {
        let value = self.value(at)?;
        self.write(at, term + value)
    }

    /// `one` が `other` より大きいか (COMISS と JA)。旗を集める。
    ///
    /// # 契約
    /// - 後: 大きいときだけ真。NaN なら偽 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self.seen
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn above(&mut self, one: Single, other: Single) -> bool {
        self.order(one, other) == Some(Ordering::Greater)
    }

    /// `one` が `other` 以上か (COMISS と JAE)。旗を集める。
    ///
    /// # 契約
    /// - 後: 大きいか等しいときだけ真。NaN なら偽 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self.seen
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn reaches(&mut self, one: Single, other: Single) -> bool {
        let order = self.order(one, other);
        matches!(order, Some(Ordering::Greater | Ordering::Equal))
    }

    /// 二つの値が等しいか。旗を集める。
    ///
    /// # 契約
    /// - 後: 等しいときだけ真。NaN なら偽 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self.seen
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> bool)]
    pub(super) fn equals(&mut self, one: Single, other: Single) -> bool {
        self.order(one, other) == Some(Ordering::Equal)
    }

    /// 二つの値の大小。旗を集める。
    ///
    /// # 契約
    /// - 拒む: NaN なら `None`
    /// - 後: 大小 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self.seen
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> Option<Ordering>)]
    fn order(&mut self, one: Single, other: Single) -> Option<Ordering> {
        let (order, raised) = one.order(other);
        self.note(raised);
        order
    }
}
