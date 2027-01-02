//! `CreateToolbarEx`。CreateWindowExW で帯を作り、ボタンと Windows の画像の番号を置く。

use sake_winapi::word::Word;
use sake_winapi::args::{Flags, Hinstance, Hwnd, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::{Bars, Function, Next, Pending, Procedure, Request, Told, ask, done, held, mismatched, refused, settling};
use super::super::{Counted, Read, Request as Creation, Slot, button_at, read, system_images};
use crate::cases::Comctl32Case;

/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
/// 作るときの幅と高さ (CCS_NORESIZE の帯はこの大きさのまま。guest/toolbarex.golden)。
const WIDTH: u32 = 100;
const HEIGHT: u32 = 30;
/// ボタンの数の上限。
const LIMIT: u32 = 0x1000;

fn creation() -> Halt {
    refused(Comctl32Case::ToolbarCreation)
}

/// CreateToolbarEx の引数 (親・様式・番号・画像の数・モジュール・画像・ボタン・ボタンの数・ボタンの幅と高さ・画像の幅と高さ・TBBUTTON の大きさ)。
type Arguments = (Hwnd, Flags, Number, Number, Hinstance, Number, Va, Number, Number, Number, Number, Number, Number);

/// `CreateToolbarEx`。
pub struct CreateToolbarEx;

impl Operation for CreateToolbarEx {
    type Args = Arguments;
    type State<'a> = Bars<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(_: Bars<'_>, (parent, style, id, _bitmaps, instance, bitmap, list, count, cx, cy, width, height, size): Arguments) -> Procedure {
        let default_sizes = [cx.0, cy.0, width.0, height.0] == [0; 4];
        let images = system_images(&Creation { instance: instance.0, bitmap: bitmap.0, size: size.0, default_sizes }).ok_or_else(creation)?;
        if count.0 > LIMIT {
            return Err(creation());
        }
        let pending = Pending { list: list.get(), count: count.0, images };
        ask(Request::Atom, Next::Registered(pending, style.0, id.0, parent.0))
    }

    fn resume(mut state: Bars<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Registered(pending, style, id, parent), Told::Value(class)) => {
                let args = vec![0, class, 0, style | WS_CHILD, 0, 0, WIDTH, HEIGHT, parent, id, 0, 0];
                ask(Request::Call(Function::CreateWindow, args), Next::Created(pending))
            }
            (Next::Created(pending), Told::Value(hwnd)) => created(&mut state, pending, hwnd),
            (Next::Settling(hwnd, counted, answer), Told::Seen(seen)) => settling::tall(state.bars, hwnd, (counted, answer), seen),
            (Next::Placing(hwnd, answer, style, height), Told::Client(client)) => settling::placed(hwnd, (answer, style, height), client),
            (Next::Answered(value), Told::Value(_)) => done(value),
            _ => Err(mismatched()),
        }
    }
}

/// CreateWindowExW が戻った: ボタンと画像を置いて、大きさを決め直して帯を返す。
///
/// # 契約
/// - 拒む: 状態の無い帯、文字のあるボタン
/// - 失敗: 読めない番地
/// - 後: 作れなければ 0、他はボタンを置いて帯のハンドル @test(sake::guests toolbarex::the_default_host_matches_windows)
fn created(state: &mut Bars<'_>, pending: Pending, hwnd: u32) -> Procedure {
    if hwnd == 0 {
        return done(0);
    }
    let mut added = Vec::new();
    for index in 0..pending.count {
        let words = state.guest.words::<5>(Va::new(button_at(Slot { list: pending.list, index }, Word::Narrow)))?;
        let Read { button, string } = read(&words);
        if string != 0 {
            return Err(creation());
        }
        added.push(button);
    }
    let bar = &mut held(state.bars, Hwnd(hwnd))?.state;
    bar.sized = true;
    bar.system = Some(pending.images);
    bar.buttons.extend(added);
    settling::settle(Hwnd(hwnd), Counted::Images, hwnd)
}
