//! WebBrowser の部品 (guest/crt/sakeweb.c) の HTML を、ランタイムの側 ([`crate::host::page`]) へ任せる。
//!
//! 部品が開いている間、部品のウィンドウの画面の場所と見えるかを覚え、互換層がゲストへ答える度に、変わっていれば知らせる。
//! 開いた部品が無ければ何もしない。

#[cfg(kani)]
mod proofs;


use kome::ProcessId;

use crate::end::End;
use crate::guest::Va;
use crate::host::Output;
use crate::host::page::{Page, PagePlace, PageView};
use crate::win::abi::{self, Guest};
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::user32::{Hwnd, Rect, User};
use crate::win::{Reply, Windows, state};

/// 開いている部品 (そのウィンドウから、覚えたことへ)。
#[derive(Debug)]
pub(in crate::win) struct Pages<T = Opened>(Vec<(Hwnd, T)>);

impl<T> Default for Pages<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// 開いている部品一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Opened {
    /// 部品を開いたプロセス。
    process: ProcessId,
    /// 最後に知らせた場所。
    told: PagePlace,
}

impl<T> Pages<T> {
    /// 部品 `view` を開いたと、`opened` と共に覚える。
    ///
    /// # 契約
    /// - 後: `view` が開いている @kani(user_page_lifetime)
    /// - 変える: self
    fn open(&mut self, view: Hwnd, opened: T) {
        self.close(view);
        self.0.push((view, opened));
    }

    /// 部品 `view` が開いているか。
    ///
    /// # 契約
    /// - 後: 開いて閉じていなければ真 @kani(user_page_lifetime)
    fn is_open(&self, view: Hwnd) -> bool {
        self.0.iter().any(|entry| entry.0 == view)
    }

    /// 部品 `view` を閉じる。開いていたか。
    ///
    /// # 契約
    /// - 後: `view` は開いていない。答えは開いていたか @kani(user_page_lifetime)
    /// - 変える: self
    fn close(&mut self, view: Hwnd) -> bool {
        let Some(at) = self.0.iter().position(|entry| entry.0 == view) else { return false };
        self.0.remove(at);
        true
    }
}

/// クライアントの長方形 `client` の部品の場所。
///
/// # 契約
/// - 後: 長方形の左上と大きさ (逆転した軸は 0) @kani(user_page_place)
fn place_of(client: Rect, shown: bool) -> PagePlace {
    let (width, height) = client.size();
    PagePlace { left: client.left, top: client.top, width, height, shown }
}

/// 部品のウィンドウ `hwnd` の今の場所。
///
/// # 契約
/// - 拒む: 無いウィンドウは `None`
/// - 後: クライアントの長方形の画面の座標と、祖先を含めて見えるか @test(sake::webpage the_page_follows_its_window)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<PagePlace>)]
fn placed(user: &User, hwnd: Hwnd) -> Option<PagePlace> {
    Some(place_of(user.window(hwnd.0)?.client, super::family::shown(user, hwnd)))
}

/// `PageOpen(hwnd)`: 部品のウィンドウ `hwnd` の部品を開く。
///
/// # 契約
/// - 前: `hwnd` は sake の部品が作った、まだ開いていないウィンドウ @caller
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: 今の場所で開いたと知らせ、場所を覚える @test(sake::webpage the_page_follows_its_window)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn page_open(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let place = placed(ctx.dll(), Hwnd(hwnd)).ok_or(state("開く部品のウィンドウが無い"))?;
    let process = ctx.process();
    ctx.dll_mut().pages.open(Hwnd(hwnd), Opened { process, told: place });
    ctx.env().outputs.push(Output::Page(Page::Open { view: PageView(hwnd), place }));
    Ok(Reply::Return(TRUE))
}

/// `PageLoad(hwnd, stream)`: 部品の文書を、流れ `stream` の終わりまでのバイト列に替える。
///
/// # 契約
/// - 前: `hwnd` は開いている部品のウィンドウ @caller
/// - 拒む: 開いていない部品は内部の不変条件の違反。中身を読めない流れは `End`
/// - 後: CreateStreamOnHGlobal の流れなら、中身の全てを替えた文書として知らせて TRUE。他の流れは何も知らせずに FALSE @test(sake::webpage the_page_follows_its_window)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn page_load(ctx: &mut Ctx<'_, '_, User>, (hwnd, stream): (u32, u32)) -> Result<Reply, End> {
    if !ctx.dll().pages.is_open(Hwnd(hwnd)) {
        return Err(state("開いていない部品の文書"));
    }
    let Some((at, len)) = super::needs::stream_contents(ctx, "Shell.Explorer", stream)? else {
        return Ok(Reply::Return(FALSE));
    };
    let mut html = vec![0; crate::guest::host_len(len)];
    abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut html).or_fault()?.map_err(|_| state("流れの中身を読めない"))?;
    let at = ctx.now();
    ctx.env().outputs.push(Output::Page(Page::Load { view: PageView(hwnd), at, html }));
    Ok(Reply::Return(TRUE))
}

/// `PageClose(hwnd)`: 部品を閉じる。
///
/// # 契約
/// - 拒む: なし
/// - 後: 開いている部品なら閉じたと知らせて忘れ TRUE。他は何もせずに FALSE @test(sake::webpage the_page_follows_its_window)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn page_close(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    if !ctx.dll_mut().pages.close(Hwnd(hwnd)) {
        return Ok(Reply::Return(FALSE));
    }
    ctx.env().outputs.push(Output::Page(Page::Close { view: PageView(hwnd) }));
    Ok(Reply::Return(TRUE))
}

impl Windows {
    /// 開いている部品のうち、場所か見えるかが変わったものを知らせる。
    ///
    /// # 契約
    /// - 後: 変わった部品の新しい場所を、ウィンドウの番号の順に知らせて覚える。変わっていなければ何も知らせない @test(sake::webpage the_page_follows_its_window)
    /// - 変える: env, self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn pages_settled(&mut self, env: &mut Env<'_>) {
        if self.user32.pages.0.is_empty() {
            return;
        }
        let moved: Vec<(Hwnd, PagePlace)> = self.user32.pages.0.iter().filter_map(|(hwnd, opened)| placed(&self.user32, *hwnd).filter(|now| *now != opened.told).map(|now| (*hwnd, now))).collect();
        for (hwnd, place) in moved {
            if let Some((_, opened)) = self.user32.pages.0.iter_mut().find(|entry| entry.0 == hwnd) {
                opened.told = place;
            }
            env.outputs.push(Output::Page(Page::Place { view: PageView(hwnd.0), place }));
        }
    }

    /// 今のプロセスの終わりに、そのプロセスが開いたままの部品を閉じる。
    ///
    /// # 契約
    /// - 後: 今のプロセスの開いている部品を全て、ウィンドウの番号の順に閉じたと知らせて忘れる @test(sake::webpage the_page_follows_its_window)
    /// - 変える: env, self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn pages_closed(&mut self, env: &mut Env<'_>) {
        let process = self.core.process;
        self.user32.pages.0.retain(|(hwnd, opened)| {
            let kept = opened.process != process;
            if !kept {
                env.outputs.push(Output::Page(Page::Close { view: PageView(hwnd.0) }));
            }
            kept
        });
    }
}
