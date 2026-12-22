//! 答えを書く場所と、答えと重なる入力の見分け。

use crate::end::End;
use crate::guest::{self, Va};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3dx9Case;
use crate::win::ctx::Ctx;
use crate::win::d3dx9::D3dx9;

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
    #[flux_rs::spec(fn(&str, Va) -> Self)]
    pub(super) const fn new(api: &'static str, at: Va) -> Self {
        Target { api, at }
    }

    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: 作ったときの名前 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前を返すだけ
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn api(self) -> &'static str {
        self.api
    }

    /// 答えの番地。
    ///
    /// # 契約
    /// - 後: 作ったときの番地 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    #[flux_rs::spec(fn(Self) -> Va)]
    pub(super) const fn at(self) -> Va {
        self.at
    }

    /// 番地 `other` からの `W` 語が、答えの場所と重なるか。
    ///
    /// # 契約
    /// - 後: 重なる番地が在れば真 @kani(guest_ranges_overlap)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Va) -> bool)]
    pub(super) fn covers<const W: usize>(self, other: Va) -> bool {
        guest::overlaps(self.at.get(), size_of::<[u32; N]>(), other.get(), size_of::<[u32; W]>())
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

/// 答えの並びと入力の並びを、実機と同じ答えになる重なり方で置いているか。
///
/// 並びは (答え、答えの幅、入力、入力の幅) で、答えの要素は `O` 語、入力の要素は `I` 語。
///
/// # 契約
/// - 後: 答えの要素どうしが重ならず、二つの並びが離れているか、同じ幅で始まりも同じか、同じ幅の構造体の別の場所に在れば真。真なら、始まりが同じ場合を除いてどの答えの要素もどの入力の要素とも重ならない @kani(d3dx_elements_within) @kani(d3dx_nested_layouts) @kani(d3dx_outputs_apart) @kani(d3dx_separate_elements) @kani(d3dx_separate_layouts)
///
/// 篩型で絞らない: 番地・幅・個数はどの値でも (64 ビットで比べる)
#[flux_rs::spec(fn((Va, u32, Va, u32), u32) -> bool)]
pub(super) fn laid_apart<const I: usize, const O: usize>((out, out_step, input, in_step): (Va, u32, Va, u32), count: u32) -> bool {
    let (out_len, in_len) = (guest::len64(size_of::<[u32; O]>()), guest::len64(size_of::<[u32; I]>()));
    let more = u64::from(count.saturating_sub(1));
    if more != 0 && u64::from(out_step) < out_len {
        return false;
    }
    let (out_at, in_at) = (u64::from(out.get()), u64::from(input.get()));
    let end = |start: u64, step: u32, len: u64| start.saturating_add(more.saturating_mul(u64::from(step))).saturating_add(len);
    if count == 0 || end(out_at, out_step, out_len) <= in_at || end(in_at, in_step, in_len) <= out_at {
        return true;
    }
    if out_step != in_step {
        return false;
    }
    // 幅の中での、答えの始まりから見た入力の始まり。入力が前に在れば、余りを幅から折り返す。
    let Some(rest) = input.get().abs_diff(out.get()).checked_rem(out_step) else { return out == input };
    let offset = u64::from(if input.get() >= out.get() || rest == 0 { rest } else { out_step.saturating_sub(rest) });
    out == input || (out_len <= offset && offset.saturating_add(in_len) <= u64::from(out_step))
}
