//! 使われている範囲の表 ([`Areas`]) と、置いた内容 ([`Space`]) の間: 使われていても、触れるまで内容は置かない。
//! 触れた所に内容を置くことと、触れながらゲストのメモリを写すことを、OS に依らずに行う。

use kome::Access;
use sake_guestmem::region::Region;

use crate::abort::Abort;
use crate::areas::{Area, Areas, Kind, SharedObject};
use crate::space::{Object, PAGE_BYTES, Space, Window, page_down, within_page};

/// 触れた番地の周りに、一度に内容を置く幅 (番地の並びの区切り)。
const WINDOW: u64 = 64 * PAGE_BYTES;

/// 空いている番地と、OS の層が内容を持つ所 ([`Kind::Shown`]・[`Kind::Kernel`]・ファイルの対応づけ) に触れたときの、OS の決まり。
pub trait Growth {
    /// すぐ上の範囲 `area` を、触れた番地のページ `to` まで下へ広げるか決め、広げるなら広げる。
    ///
    /// # 契約
    /// - 前: `to` はページの境で、`to` から `area` までは空いている @caller
    /// - 後: 広げたなら `to` は範囲の中で真、広げないなら何も変えずに偽 @test(copies_touch_what_is_used)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool;

    /// 範囲 `area` の、触れたページ `page` に内容を置き、`access` を許されるようにする。
    ///
    /// # 契約
    /// - 後: `page` への `access` が許されれば真、そこに内容が無ければ偽 @test(shown_pages_come_from_the_personality)
    fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort>;
}

/// 触れるまで内容を置かないメモリ。
pub struct Demand<'a, R, G> {
    /// 内容を置いてある所。
    pub space: Space<'a, R>,
    /// 使われている所。
    pub areas: &'a mut Areas,
    /// 空いている番地に触れたときの決まり。
    pub grow: G,
}

impl<R: Region, G: Growth> Demand<'_, R, G> {
    /// 内容を置いていない番地 `at` への `access` を、できるなら許されるようにする: 使われていて権限もあれば、周りに 0 のページを
    /// 置く。やり直せるかを返す。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 使われていて権限があり、内容を持てる番地なら、そのページに内容を置いて真。他は偽 @test(copies_touch_what_is_used)
    /// - 失敗: 変えうる self — 広げた後で資源が尽きる @test(a_copy_out_of_resources_stops)
    #[flux_rs::spec(fn(&mut Self, u64, Access) -> Result<bool, Abort>)]
    pub fn touch(&mut self, at: u64, access: Access) -> Result<bool, Abort> {
        let page = page_down(at);
        let Some(found) = self.areas.at_or_above(page) else { return Ok(false) };
        if found.start > page && !self.grow.grow(self.areas, found, page) {
            return Ok(false);
        }
        if !found.prot.allows(access) {
            return Ok(false);
        }
        match found.kind {
            Kind::Absent(_) => return Ok(false),
            Kind::Shown(_) | Kind::Kernel(_) | Kind::Shared(SharedObject::File(_)) => return self.grow.fill(&mut self.space, found, page, access),
            Kind::Shared(SharedObject::Segment(attached)) => {
                let window = Window { object: Object::Segment(attached.content), base: attached.base, within: found.start..found.end };
                return self.space.place_sparse(&window, page, found.prot);
            }
            Kind::Shared(SharedObject::Queue(mapped)) => {
                let window = Window { object: Object::Queue { number: mapped.number, part: mapped.part }, base: mapped.base, within: found.start..found.end };
                return self.space.place_sparse(&window, page, found.prot);
            }
            Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Shared(SharedObject::Anonymous { .. }) => {}
        }
        let window = page.saturating_sub(page % WINDOW);
        self.space.populate(page, &(window.max(found.start.min(page))..window.saturating_add(WINDOW).min(found.end)), found.prot)?;
        Ok(true)
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から読めた長さ @test(copies_touch_what_is_used)
    /// - 失敗: 変えうる out, self — 前の部分を読んだ後で止まる @test(a_copy_out_of_resources_stops)
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, Abort>)]
    pub fn copy_in(&mut self, at: u64, out: &mut [u8]) -> Result<usize, Abort> {
        let mut done = 0usize;
        while done < out.len() {
            let Some(from) = at.checked_add(sake_mem::guest::len64(done)) else { break };
            let until = done.saturating_add(within_page(from, out.len().saturating_sub(done)));
            let Some(piece) = out.get_mut(done..until) else { break };
            if self.space.read(from, piece)? {
                done = until;
            } else if !self.touch(from, Access::Read)? {
                break;
            }
        }
        Ok(done)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から書けた長さ @test(copies_touch_what_is_used)
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる @test(a_copy_out_of_resources_stops)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<usize, Abort>)]
    pub fn copy_out(&mut self, at: u64, data: &[u8]) -> Result<usize, Abort> {
        let mut done = 0usize;
        while done < data.len() {
            let Some(to) = at.checked_add(sake_mem::guest::len64(done)) else { break };
            let until = done.saturating_add(within_page(to, data.len().saturating_sub(done)));
            let Some(piece) = data.get(done..until) else { break };
            if self.space.write(to, piece)? {
                done = until;
            } else if !self.touch(to, Access::Write)? {
                break;
            }
        }
        Ok(done)
    }
}
