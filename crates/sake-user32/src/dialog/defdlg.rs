//! DefDlgProcA・W の借りる状態と頼みの運び方。処理は [`sake_user32_core::dialog::proc`]。

use sake_winapi::encoding::Encoding;
use core::fmt::Debug;

use kome::ThreadId;
use sake::end::{End, Unsupported};
use sake::win::Reply;
use sake::win::args::MessageNumber;
use sake::win::portable::MessageWparam;
use sake_user32_core::message::narrow;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{MessageAnswer, Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::dialog::proc::{DefAsk, Letter, Procedures, Proceeding};
use sake_user32_core::le::dword;
use sake_user32_core::dialog::state::{dlgproc_offset};
use sake::win::word::Word;

use crate::api::procedure_args;
use crate::seq::{Check, Done, Param, Send, Step};
use crate::{Hwnd, User};
use super::{DWLP_MSGRESULT, own_class, put_word};

/// DLGWINDOWEXTRA。
const DLGWINDOWEXTRA: usize = 30;

impl Procedures for User {
    fn dlgproc(&self, hwnd: Hwnd, width: Word) -> u32 {
        dword(self.words.extra(hwnd), dlgproc_offset(width))
    }

    fn result(&self, hwnd: Hwnd, width: Word) -> MessageAnswer {
        let extra = self.words.extra(hwnd);
        let low = dword(extra, DWLP_MSGRESULT);
        match width {
            Word::Narrow => MessageAnswer::short(low),
            Word::Wide => {
                let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), dword(extra, DWLP_MSGRESULT.saturating_add(4)).to_le_bytes());
                MessageAnswer(u64::from_le_bytes([a, b, c, d, e, f, g, h]))
            }
        }
    }

    fn clear_result(&mut self, hwnd: Hwnd, width: Word) {
        put_word(self.words.extra_mut(hwnd), DWLP_MSGRESULT, 0);
        if width == Word::Wide {
            put_word(self.words.extra_mut(hwnd), DWLP_MSGRESULT.saturating_add(4), 0);
        }
    }

    fn message_box(&self, hwnd: Hwnd) -> bool {
        self.message_boxes.get(&hwnd).copied().and_then(sake_user32_core::msgbox::kind).is_some()
    }

    fn holds_dialog_words(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).guest_class() && self.words.extra(hwnd).len() >= DLGWINDOWEXTRA
    }

    fn deactivated(&self, hwnd: Hwnd) -> bool {
        self.marks.deactivations(hwnd) != 0
    }

    fn point_arrow(&mut self, thread: ThreadId) {
        self.cursors.select(thread, Some(crate::cursor::ARROW));
    }
}

/// DefDlgProc の借りる状態。
pub(super) fn proceeding<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Proceeding<'a> {
    let thread = ctx.thread();
    let (user, _, _, _) = ctx.layers();
    Proceeding { thread, state: user }
}

/// 頼み `ask` を果たす。
fn carried<N: Save + Clone + Debug + 'static>(ask: DefAsk, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<MessageAnswer>, N>, End> {
    match ask {
        DefAsk::Call { target, letter: Letter { hwnd, message, wparam, lparam } } => {
            let args = procedure_args(hwnd, message, Arg::Exact(wparam), Arg::Exact(lparam.value));
            Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
        }
        DefAsk::MessageBox(Letter { hwnd, message, wparam, .. }) => {
            let wparam = narrow(wparam).map_err(|lost| End::Unsupported(Unsupported::Wide { api: "DefDlgProc", lost }))?;
            let kind = ctx.dll().message_boxes.get(&hwnd).copied().and_then(sake_user32_core::msgbox::kind).ok_or(state("箱が無い"))?;
            Ok(match crate::msgbox::default(ctx, hwnd, kind, message, wparam)? {
                Some(reply) => Carried::Later(reply),
                None => Carried::Now(None, keep),
            })
        }
        DefAsk::Window { encoding, letter: Letter { hwnd, message, wparam, lparam }, font } => {
            if let Some(font) = font {
                crate::needs::delete_font(ctx, sake_gdi32::Hgdi(font));
            }
            // x64 の WINDOWPOS のような幅で形の変わる構造体は、DefWindowProc の行と同じく写しを読む (guest/x64dlgadopt.golden)。
            let args = (hwnd, MessageNumber(message), MessageWparam(wparam), lparam);
            let reply = match encoding {
                Encoding::Wide => crate::defproc::def_window_proc_row_w(ctx, args),
                Encoding::Ansi => crate::defproc::def_window_proc_row_a(ctx, args),
            };
            reply.map(Carried::Later)
        }
        DefAsk::Run(sequence) => {
            let thread = ctx.thread();
            crate::seq::run(ctx, thread, sequence.acts.into_iter().map(super::end::step).collect(), Done::Value(sequence.value)).map(Carried::Later)
        }
        DefAsk::Erase { hwnd, dc } => {
            let thread = ctx.thread();
            let send = Send { hwnd, message: own_class::WM_CTLCOLORDLG, wparam: Param::Value(dc), lparam: Param::Value(hwnd.0), check: Check::Fill { hwnd, dc } };
            crate::seq::run(ctx, thread, vec![Step::Send(send)], Done::Value(sake::win::api::TRUE)).map(Carried::Later)
        }
        DefAsk::Color { message, dc } => {
            let brush = own_class::color_brush(ctx, message, dc).ok_or(state("コントロールの色の問い"))?;
            Ok(Carried::Later(Reply::Return(brush)))
        }
    }
}

impl Carry<User> for DefAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<MessageAnswer>, N>, End> {
        carried(self, ctx, keep)
    }

    fn received(arrived: Arrived<'_>) -> Result<Option<MessageAnswer>, End> {
        arrived.long().map(|answer| Some(MessageAnswer(answer)))
    }
}
