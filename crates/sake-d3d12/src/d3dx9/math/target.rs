//! 答えを書く場所と、答えと重なる入力の見分け。

use sake::end::End;
use sake::guest::{self, Va};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use crate::d3dx9::D3dx9;

/// `N` 語の答えを書く場所。入力はここを通して読むので、答えと重なる入力を見落とさない。
#[derive(Clone, Copy)]
pub(super) struct Target<const N: usize> {
    /// 呼ばれた関数の名前。
    api: &'static str,
    /// 答えの番地。
    at: Va,
}

impl<const N: usize> Target<N> {
    /// 関数 `api` の答えの場所 `at`。
    ///
    /// # 契約
    /// - 後: 受け取った名前と番地のままの場所 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (書くときに触れられなければ access violation)
    pub(super) const fn new(api: &'static str, at: Va) -> Self {
        Target { api, at }
    }

    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: 作ったときの名前 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前を返すだけ
    pub(super) const fn api(self) -> &'static str {
        self.api
    }

    /// 答えの番地。
    ///
    /// # 契約
    /// - 後: 作ったときの番地 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    pub(super) const fn at(self) -> Va {
        self.at
    }

    /// 番地 `other` からの `W` 語が、答えの場所と重なるか。
    ///
    /// # 契約
    /// - 後: 重なる番地が在れば真 @kani(guest_ranges_overlap)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    pub(super) fn covers<const W: usize>(self, other: Va) -> bool {
        guest::overlaps(guest::Extent { at: self.at.get(), len: size_of::<[u32; N]>() }, guest::Extent { at: other.get(), len: size_of::<[u32; W]>() })
    }

    /// 番地 `from` から入力を読む。答えと始まりが同じ入力は、実機でも読み終えてから書いたのと同じ答えになる。
    ///
    /// # 契約
    /// - 拒む: 始まりが違うまま答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。触れられなければ access violation
    /// - 後: 番地に在る語 @test(sake::guests dxmath::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 触れられない番地の例外を起こした
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dx9>, Va) -> Result<Result<[u32; W], Reply>, End>)]
    pub(super) fn read<const W: usize>(self, ctx: &mut Ctx<'_, '_, D3dx9>, from: Va) -> Result<Result<[u32; W], Reply>, End> {
        if from == self.at { ctx.read_or_raise(from) } else { self.read_alone(ctx, from) }
    }

    /// 番地 `from` から、実機が答えを書く途中で読み直す入力を読む。
    ///
    /// # 契約
    /// - 拒む: 答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。触れられなければ access violation
    /// - 後: 番地に在る語 @test(sake::guests dxmath::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 触れられない番地の例外を起こした
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dx9>, Va) -> Result<Result<[u32; W], Reply>, End>)]
    pub(super) fn read_alone<const W: usize>(self, ctx: &mut Ctx<'_, '_, D3dx9>, from: Va) -> Result<Result<[u32; W], Reply>, End> {
        let words = ctx.read_or_raise(from)?;
        if words.is_ok() && self.covers::<W>(from) {
            return Err(unsupported(self.api, D3dx9Case::OverlappedOut));
        }
        Ok(words)
    }

    /// `from` が NULL でなければ [`Target::read_alone`]、NULL なら `None`。
    ///
    /// # 契約
    /// - 拒む: 答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。触れられなければ access violation
    /// - 後: 番地に在る語か、NULL なら `None` @test(sake::guests dxmath::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 触れられない番地の例外を起こした
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dx9>, Va) -> Result<Result<Option<[u32; W]>, Reply>, End>)]
    pub(super) fn read_alone_or_none<const W: usize>(self, ctx: &mut Ctx<'_, '_, D3dx9>, from: Va) -> Result<Result<Option<[u32; W]>, Reply>, End> {
        if from.get() == 0 { Ok(Ok(None)) } else { Ok(self.read_alone(ctx, from)?.map(Some)) }
    }

    /// `from` が NULL でなければ [`Target::read`]、NULL なら `None`。
    ///
    /// # 契約
    /// - 拒む: 始まりが違うまま答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。触れられなければ access violation
    /// - 後: 番地に在る語か、NULL なら `None` @test(sake::guests dxnear::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 触れられない番地の例外を起こした
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dx9>, Va) -> Result<Result<Option<[u32; W]>, Reply>, End>)]
    pub(super) fn read_or_none<const W: usize>(self, ctx: &mut Ctx<'_, '_, D3dx9>, from: Va) -> Result<Result<Option<[u32; W]>, Reply>, End> {
        if from.get() == 0 { Ok(Ok(None)) } else { Ok(self.read(ctx, from)?.map(Some)) }
    }
}
