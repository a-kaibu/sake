//! 親の答えを待って進める段 ([`super`])。

use crate::User;
use crate::cases::User32Case;
use crate::Encoding;
use super::messages::NFR_UNICODE;
use crate::defproc::NFR_ANSI;
use crate::seq::Check;
use crate::seq::Step;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_user32_core::listview as model;
use sake_user32_core::listview::Change;
use sake_user32_core::listview::Plan;
use sake_user32_core::listview::Target;
use sake_user32_core::listview::Wanted;
use sake_user32_core::listview::keys;
use sake_user32_core::listview::keys::Follow;
use sake_user32_core::listview::keys::Held;
use super::note::Note;
use super::{API, LVIF_PARAM, LVIF_TEXT, items::cell_at, commit, fetch, view::height_of, notify, keyboard::pressed_key, starts, state::state_of, then, keyboard::unfocused, view::viewed};

/// 親の答えを待って進める段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Act {
    /// 組を始める。`counts` なら、拒まれた呼び出しは FALSE。
    #[save(1)]
    Start {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// 相手の CHANGING の答えを受けた。
    #[save(2)]
    Asked {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// フォーカスを手放す項目の CHANGING の答えを受けた。
    #[save(3)]
    Released {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// 状態を `apply` で変えて、違えば `told` の欄の CHANGED を送る。
    #[save(4)]
    Commit {
        #[save(1)]
        apply: Change,
        #[save(2)]
        told: Change,
    },
    /// LVM_SETITEMA の CHANGING の答えを受けた。
    #[save(5)]
    Edit {
        #[save(1)]
        item: u32,
        #[save(2)]
        mask: u32,
        #[save(3)]
        subitem: u32,
        #[save(4)]
        text: u32,
        #[save(5)]
        param: u32,
        /// `text` が UTF-16 か。
        #[save(6)]
        wide: bool,
    },
    /// 親の答えた文字を入れ物へ写す。`length` なら写した長さ、他は TRUE を答える。
    #[save(6)]
    Copy {
        #[save(1)]
        buffer: u32,
        #[save(2)]
        room: u32,
        #[save(3)]
        wanted: fetch::Wanted,
        /// 呼び出し側が UTF-16 で受けるか。
        #[save(4)]
        wide: bool,
        /// 親に貸した入れ物 (無ければ 0)。
        #[save(5)]
        lent: u32,
    },
    /// LVN_DELETEALLITEMS を送る。
    #[save(7)]
    DeleteAll,
    /// LVN_DELETEALLITEMS の答えを受けた。
    #[save(8)]
    Cleared,
    /// 終わりの項目を消す。
    #[save(9)]
    DropLast,
    /// 知らせ終えた項目を消す。
    #[save(10)]
    Remove(#[save(1)] u32),
    /// 項目を足した後の LVN_INSERTITEM。
    #[save(11)]
    Inserted(#[save(1)] u32),
    /// LVN_KEYDOWN の答えを受けた。親が 0 を返せばキーの動きをする。
    #[save(12)]
    Pressed {
        #[save(1)]
        vk: u32,
        #[save(2)]
        held: Held,
    },
    /// 選んだ項目の選びを全て外す。
    #[save(13)]
    Clear,
    /// フォーカスを外す CHANGING を送る。
    #[save(14)]
    Release {
        #[save(1)]
        item: u32,
        #[save(2)]
        then: Follow,
    },
    /// その答えを受けた。
    #[save(15)]
    Unfocus {
        #[save(1)]
        change: Change,
        #[save(2)]
        then: Follow,
    },
    /// フォーカスを手放した後の動き。
    #[save(16)]
    Follow(#[save(1)] Follow),
    /// キーの動きの後で、項目を見えるようにする。
    #[save(17)]
    Show(#[save(1)] u32),
    /// 親の WM_NOTIFYFORMAT の答えを受けた。
    #[save(19)]
    Format,
    /// マウスのボタンの段。
    #[save(18)]
    Press(#[save(1)] super::press::Press),
}

/// 親の答え `answer` を受けて段 `act` を行い、続きの段を返す。
///
/// # 契約
/// - 拒む: 一覧が無いか、ゲストのメモリを読み書きできなければ `End`
/// - 後: 状態を変えて、続きの知らせの段 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を変えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Act, u32) -> Result<Vec<Step>, End>)]
pub(crate) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act, answer: u32) -> Result<Vec<Step>, End> {
    // 親が知らせの中で一覧を壊した後の段は、何もしない。
    if !ctx.dll().inherited.contains_key(&hwnd) {
        return Ok(Vec::new());
    }
    let refused = |counts: bool| if counts { vec![Step::Finish(0)] } else { Vec::new() };
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    Ok(match act {
        Act::Start { plan, counts } => match list.row(plan.target.item) {
            Some(_) => vec![notify(list, hwnd, Note::Changing(plan.target), Check::Answer), then(hwnd, Act::Asked { plan, counts })],
            None => Vec::new(),
        },
        Act::Asked { plan, counts } if answer == 0 => match plan.release {
            Some(release) => vec![notify(list, hwnd, Note::Changing(release), Check::Answer), then(hwnd, Act::Released { plan, counts })],
            None => vec![commit(hwnd, plan.target, plan.target)],
        },
        Act::Released { plan, .. } if answer == 0 => {
            let release = plan.release.map(|release| commit(hwnd, release, release));
            release.into_iter().chain([commit(hwnd, plan.target, plan.target)]).collect()
        }
        // 親がフォーカスを手放すのを拒んだら、相手の他の欄だけを変える。
        Act::Released { plan, .. } => vec![commit(hwnd, plan.target.without_focus(), plan.target)],
        Act::Asked { counts, .. } => refused(counts),
        Act::Commit { apply, told } => {
            let Some(row) = list.row_mut(apply.item) else { return Ok(Vec::new()) };
            let (was, now) = (told.current(row.state), apply.applied(row.state));
            if now == row.state {
                Vec::new()
            } else {
                row.state = now;
                // 起点の無い一覧では、フォーカスを立てた項目が起点になる。
                if apply.applied(0) & model::FOCUSED != 0 {
                    list.mark = list.mark.or(Some(apply.item));
                }
                vec![notify(list, hwnd, Note::Changed { change: told, was }, Check::Nothing)]
            }
        }
        Act::Edit { item, mask, subitem, text, param, wide } => {
            if subitem == 0 && answer != 0 {
                return Ok(refused(true));
            }
            let cell = if mask & LVIF_TEXT != 0 {
                match cell_at(ctx, text, encoding_of(wide))? {
                    Ok(cell) => Some(cell),
                    Err(_) => return Err(unsupported(API, User32Case::UnreadableWritableMemory)),
                }
            } else {
                None
            };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let Some(row) = list.row_mut(item) else { return Ok(Vec::new()) };
            // 文字を替えた知らせはいつも LVIF_TEXT を持ち、利用者の値は違うときだけ。
            let changed = model::edited(mask, row.param != param);
            if let Some(cell) = cell {
                row.set_cell(subitem, cell);
            }
            if mask & LVIF_PARAM != 0 {
                row.param = param;
            }
            if subitem == 0 && changed != 0 { vec![notify(list, hwnd, Note::Edited { item, after: true, changed }, Check::Nothing)] } else { Vec::new() }
        }
        Act::Copy { buffer, room, wanted, wide, lent } => vec![Step::Finish(fetch::deliver(ctx, hwnd, answer, (buffer, room, wanted, wide, lent))?)],
        Act::DeleteAll => vec![notify(list, hwnd, Note::DeletingAll, Check::Answer), then(hwnd, Act::Cleared)],
        Act::Cleared if answer == 0 => vec![then(hwnd, Act::DropLast)],
        Act::Cleared => {
            list.rows.clear();
            list.mark = None;
            list.top = Some(0);
            Vec::new()
        }
        Act::DropLast => {
            if let Some(last) = list.count()?.checked_sub(1) {
                vec![notify(list, hwnd, Note::Deleting(last), Check::Nothing), then(hwnd, Act::Remove(last)), then(hwnd, Act::DropLast)]
            } else {
                list.top = Some(0);
                Vec::new()
            }
        }
        Act::Remove(item) => {
            if list.row(item).is_some() {
                list.rows.remove(sake::guest::host_len(item));
                list.mark = model::mark_deleted(list.mark, model::Removed { at: item, left: list.count()? });
            }
            Vec::new()
        }
        Act::Format => {
            list.unicode = match answer {
                NFR_ANSI => false,
                NFR_UNICODE => true,
                _ => return Err(unsupported(API, User32Case::NonDefaultAnswer)),
            };
            Vec::new()
        }
        Act::Inserted(item) => vec![notify(list, hwnd, Note::Inserted(item), Check::Nothing)],
        Act::Pressed { vk, held } => pressed_key(list, hwnd, (vk, held), (answer, height))?,
        // 親がフォーカスを手放すのを拒んで移らなかった項目は、見えるようにしない。
        Act::Show(item) => {
            if list.row(item).is_some_and(|row| row.state & model::FOCUSED != 0) {
                list.top = Some(viewed(list, height).shown(item));
            }
            Vec::new()
        }
        Act::Clear => {
            let states = list.states();
            let plans = model::set_state(&states, Target::All, Wanted { mask: model::SELECTED, bits: 0 }, list.single).ok_or(sake::win::state("一覧の選びを外せない"))?;
            starts(hwnd, plans)
        }
        Act::Release { item, then: follow } => {
            let change = Change { item, mask: model::FOCUSED, bits: 0 };
            vec![notify(list, hwnd, Note::Changing(change), Check::Answer), then(hwnd, Act::Unfocus { change, then: follow })]
        }
        Act::Unfocus { change, then: follow } => unfocused(hwnd, change, follow, answer),
        Act::Press(step) => super::press::act(ctx, hwnd, step, answer)?,
        Act::Follow(follow) => {
            let states = list.states();
            let plans = keys::follow(&states, follow, list.single).ok_or(sake::win::state("移る先の項目が無い"))?;
            starts(hwnd, plans)
        }
    })
}

/// UTF-16 の呼び方か ANSI の呼び方か。
const fn encoding_of(wide: bool) -> Encoding {
    if wide { Encoding::Wide } else { Encoding::Ansi }
}
