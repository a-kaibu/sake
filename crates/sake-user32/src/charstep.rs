//! 文字を一つ進む・戻る関数の表と、コードページの先頭のバイトの表。関数と規則は [`sake_user32_core::charstep`] にある。

use sake::run::CodePage;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::charstep::calls::{Leads, View, char_next_a, char_next_ex_a, char_next_w, char_prev_a, char_prev_ex_a, char_prev_w};

use crate::User;
use crate::frame::FirstUse;
#[cfg(any(test, kani))]
use sake_num::{Absent, OrAbsent};
#[cfg(any(test, kani))]
use sake_user32_core::charstep::{Pair, is_lead, next_width};

include!(concat!(env!("OUT_DIR"), "/charpages_table.rs"));

/// 文字を進む・戻る関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CharNextA", narrow pure(view) char_next_a, FirstUse::UNMEASURED),
    row!(User32, "CharNextExA", narrow pure(view) char_next_ex_a, FirstUse::CALLED),
    row!(User32, "CharNextW", narrow pure(view) char_next_w, FirstUse::CALLED),
    row!(User32, "CharPrevA", narrow pure(view) char_prev_a, FirstUse::CALLED),
    row!(User32, "CharPrevExA", pure(view) char_prev_ex_a, FirstUse::CALLED),
    row!(User32, "CharPrevW", narrow pure(view) char_prev_w, FirstUse::CALLED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (_, _, core, env) = ctx.layers();
    let (ansi, thread_acp) = (core.code_page, core.thread_page(thread, 3));
    View { ansi, leads: page_leads, thread_acp, guest: Guest::new(env, process) }
}

/// 日本語の設定のコードページ。
const JAPANESE_PAGE: u16 = 932;

/// コードページ `page` の先頭のバイトの範囲。0 から 3 は設定 `ansi` のコードページ。
///
/// # 契約
/// - 拒む: 使えないコードページなら `None`
/// - 後: 測った範囲 (先頭のバイトの無いコードページは空) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests japan::charpages::the_japanese_host_matches_windows)
fn page_leads(page: u16, ansi: CodePage) -> Option<Leads> {
    let page = match (page, ansi) {
        (0..=3, CodePage::Western) => return Some(&[]),
        (0..=3, CodePage::Japanese) => JAPANESE_PAGE,
        _ => page,
    };
    if let Ok(index) = PAGE_LEADS.binary_search_by_key(&page, |&(with_leads, _)| with_leads) {
        return PAGE_LEADS.get(index).map(|&(_, leads)| leads);
    }
    let index = VALID_PAGES.partition_point(|&(_, end)| end < page);
    let &(start, _) = VALID_PAGES.get(index)?;
    if start <= page { Some(&[]) } else { None }
}

/// 日本語の設定の一字の幅の性質: CP932 の先頭のバイトに続くバイトがあれば 2、ほかのバイトは 1、終わりの 0 は 0。
#[cfg(any(test, kani))]
pub(super) fn japanese_steps_hold(first: u8, second: u8) {
    let step = match first {
        0 => 0,
        _ if sake_kernel32_core::codepage::cp932::is_lead(first) && second != 0 => 2,
        _ => 1,
    };
    let leads = page_leads(0, CodePage::Japanese).absent(Absent::NotFound, &[]);
    assert_eq!(next_width(Pair { first, second }, is_lead(leads, first)), step);
}

#[cfg(test)]
mod tests {
    /// 日本語の設定の一字の幅は CP932 の先頭のバイトの規則と同じ (Kani の `user_japanese_char_steps` と同じ性質を、全ての
    /// 先頭のバイトで確かめる)。
    #[test]
    fn japanese_steps_follow_the_lead_bytes() {
        for first in 0..=u8::MAX {
            for second in [0, 0x40, first] {
                super::japanese_steps_hold(first, second);
            }
        }
    }
}
