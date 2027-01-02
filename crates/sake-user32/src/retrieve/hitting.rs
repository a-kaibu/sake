//! 当たりを確かめた入力の取り出し: WM_NCHITTEST の戻り、活性化の問い、WM_SETCURSOR、二度押し。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use kome::ThreadId;

use super::through::passed;
use super::{Carried, MA_ACTIVATE, Retrieve, Stage, WM_MOUSEACTIVATE, WM_SETCURSOR, call, deliver, press, retrieve_with};
use crate::cases::User32Case;
use crate::hit::{Fate, Hit};
use crate::input::{Kind, Queued};
use crate::seq::{self, Check, Done, Expect, Param, Send, Step};
use crate::{Hwnd, Message, User};
use sake_num::{Absent, OrAbsent};
use sake_user32_core::clicks::{AfterHit, Before, Looked, Pressed, Receiver, Target, Unasked, after_hit, doubles, pointed};

/// 取り出しの途中で呼んだ手続きが戻った。
///
/// # 契約
/// - 拒む: 取り出しの途中でない、下のウィンドウへ通す当たり (HTTRANSPARENT)、MA_ACTIVATE でない WM_MOUSEACTIVATE の答え、または続きを扱えなければ `End`
/// - 後: 入力が既に無ければ選び直す。当たりを確かめたら、取り除かないなら二度押しを見て返し、取り除くならホイールはそのまま、他は (活性のウィンドウの子の上で押したなら WM_MOUSEACTIVATE を送って MA_ACTIVATE を受けてから、他のボタンのメッセージなら最後のエラーを 0 にしてから) WM_SETCURSOR を送る。カーソルを決めたら取り出す @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 取り出す途中で止まる @test(an_unmappable_host_failure_stops_the_run)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, result: u32) -> Result<Reply, End> {
    let serial = match retrieve.stage {
        Stage::Fresh | Stage::Shown => return Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } | Stage::Activating { serial, .. } | Stage::Cursoring { serial, .. } => serial,
    };
    let found = ctx.dll().queues.get(&thread).and_then(|queue| queue.input().iter().find(|entry| entry.serial == serial)).copied();
    // 手続きの中で入力が取り出された。初めから選び直す。
    let Some(entry) = found else { return retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)) };
    match retrieve.stage {
        Stage::Fresh | Stage::Shown => Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } => {
            let hit = Hit::of(result);
            if hit == Hit::Transparent && passed(ctx, thread, &entry)? {
                return retrieve_with(ctx, thread, retrieve.at(Stage::Fresh));
            }
            if hit == Hit::Transparent && thread_window_below(ctx, thread, &entry) {
                return Err(unsupported("GetMessageA", User32Case::HitTransparent));
            }
            let hwnd = Hwnd(entry.message.hwnd);
            let target = if ctx.dll().desktop.activation.active() == Some(hwnd) { Target::Active } else { Target::Other };
            match after_hit(Looked { kind: entry.kind, hit, taken: retrieve.taken(), target }) {
                Err(Unasked) => Err(state("当たりを確かめないメッセージの当たりの戻り")),
                Ok(AfterHit::Finish) => finish(ctx, thread, retrieve, serial, hit),
                Ok(AfterHit::Peek) => {
                    let message = double_click(ctx, thread, &entry, hit).absent(Absent::Declined, entry.message);
                    deliver(ctx, thread, retrieve, hit.message(message), Carried { extra: entry.extra, raw: None })
                }
                Ok(AfterHit::Cursor(before)) => {
                    match before {
                        Before::Activate => {
                            let steps = press_steps(ctx.dll(), &entry, hit)?;
                            return seq::run(ctx, thread, steps, Done::Retrieve(retrieve.at(Stage::Activating { serial, hit })));
                        }
                        Before::ClearError => ctx.set_last_error(WinError::SUCCESS)?,
                        Before::Nothing => {}
                    }
                    set_cursor(ctx, retrieve, &entry, hit)
                }
            }
        }
        Stage::Activating { hit, .. } => {
            if result != MA_ACTIVATE {
                return Err(unsupported("GetMessageA", User32Case::MouseActivateAnswer));
            }
            set_cursor(ctx, retrieve, &entry, hit)
        }
        Stage::Cursoring { serial, hit } => finish(ctx, thread, retrieve, serial, hit),
    }
}

/// 活性のウィンドウの子の上で押したボタン `entry` の、WM_SETCURSOR の前の段。
///
/// Windows 実機 (guest/ctlinput.golden の check.down・ok.down): 最後のエラーを 0 にし、WS_EX_NOPARENTNOTIFY の無い子なら親へ
/// WM_PARENTNOTIFY (ボタンの番号、受ける窓のクライアントの点) を先祖へ内側から順に、子へ WM_MOUSEACTIVATE (いちばん上の親、当たりと番号) を送る。
/// ダイアログの項目 (WS_EX_NOPARENTNOTIFY) は知らせない (guest/dxclick.golden)。
///
/// # 契約
/// - 拒む: 宛先かその親が無ければ内部の不変条件の違反
/// - 後: 上の順の段 @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows) @test(sake::guests nestpush::the_default_host_matches_windows)
fn press_steps(user: &User, entry: &Queued, hit: Hit) -> Result<Vec<Step>, End> {
    let missing = || state("押したウィンドウの一番上の親が無い");
    let hwnd = Hwnd(entry.message.hwnd);
    let root = user.root(hwnd).ok_or(missing())?;
    let mut steps = vec![Step::Succeed];
    steps.extend(press::steps(user, hwnd, entry.message.message, entry.message.pt)?);
    steps.push(Step::Send(Send { hwnd, message: WM_MOUSEACTIVATE, wparam: Param::Value(root.0), lparam: Param::Value(pointed(&entry.message, hit)), check: Check::Expect(Expect::Equals(MA_ACTIVATE)) }));
    Ok(steps)
}

/// マウスの入力の宛先へ WM_SETCURSOR を送る (戻れば取り出す)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ `End`
/// - 後: 手続きを、カーソルを決める段の続きとして呼ぶ答え @test(the_input_scenario_matches_windows)
fn set_cursor(ctx: &mut Ctx<'_, '_, User>, retrieve: Retrieve, entry: &Queued, hit: Hit) -> Result<Reply, End> {
    let hwnd = Hwnd(entry.message.hwnd);
    call(ctx, hwnd, WM_SETCURSOR, hwnd.0, pointed(&entry.message, hit), retrieve.at(Stage::Cursoring { serial: entry.serial, hit }))
}

/// 当たりの確かめた入力の下 (同じ点) に、同じスレッドの別の見えるウィンドウがあるか。
fn thread_window_below(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued) -> bool {
    let pt = entry.message.pt;
    ctx.dll().windows.iter().any(|(hwnd, window)| hwnd.0 != entry.message.hwnd && window.thread == thread && crate::family::listed(window.family) && window.visible() && window.window.contains(pt))
}

/// 押したボタンが二度押しなら、二度押しのメッセージ。
fn double_click(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued, hit: Hit) -> Option<Message> {
    let Kind::Mouse { button: Some((pressed, true)), .. } = entry.kind else { return None };
    let window = ctx.dll().window(entry.message.hwnd)?;
    let class_style = ctx.dll().local.classes.get(&window.atom).map(|class| class.style).absent(Absent::NotFound, 0);
    let prior = ctx.dll().queues.get(&thread)?.click?;
    let button_control = matches!(ctx.dll().roles.of(Hwnd(entry.message.hwnd)), crate::Role::Control(control) if control.kind.presses());
    let now = Pressed { button: pressed, hwnd: Hwnd(entry.message.hwnd), time: entry.message.time, pt: entry.message.pt };
    let receiver = Receiver { class_style, button_control, tracking_menu: ctx.dll().tracks_menu(thread) };
    doubles(prior, now, hit, receiver).then_some(Message { message: entry.message.message.wrapping_add(2), ..entry.message })
}

/// 入力のメッセージを取り除いて返す。同期のキーの状態と二度押しの記録を変える。当たりが捨てるものなら、
/// 取り除かない取り出しでも列から外して、次を選び直す。
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u64, Hit) -> Result<Reply, End>)]
pub(super) fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, serial: u64, hit: Hit) -> Result<Reply, End> {
    let queue = ctx.dll().queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let entry = queue.input().iter().find(|entry| entry.serial == serial).copied().ok_or(state("入力のメッセージが無い"))?;
    let fate = hit.fate(matches!(entry.kind, Kind::Wheel { .. }));
    if !retrieve.removes() && fate == Fate::Deliver {
        return deliver(ctx, thread, retrieve, hit.message(entry.message), Carried { extra: entry.extra, raw: None });
    }
    let double = double_click(ctx, thread, &entry, hit);
    let queue = ctx.dll_mut().queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))?;
    queue.take_input(&entry, double.is_some());
    let message = double.absent(Absent::Declined, entry.message);
    let raw = if let Kind::Raw(raw) = entry.kind { Some((crate::message::words("GetMessageA", entry.message)?.lparam, raw)) } else { None };
    match fate {
        Fate::Deliver => deliver(ctx, thread, retrieve, hit.message(message), Carried { extra: entry.extra, raw }),
        Fate::Discard => retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)),
    }
}
