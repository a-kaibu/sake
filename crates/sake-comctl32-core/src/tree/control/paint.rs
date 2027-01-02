//! WM_PAINT・WM_PRINTCLIENT・WM_ERASEBKGND (guest/treepaint.golden)。親に WM_CTLCOLOREDIT で地のブラシを、NM_CUSTOMDRAW で
//! 描き始めを問うてから、[`crate::tree::paint`] の絵を描く。

use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Step;
use sake_winapi::word::Word;

use super::super::metrics::Client;
use super::super::paint::{Draw, Look};
use super::super::wire::{self, Header, Prepaint};
use super::super::{ItemId, Text, Tree};
use super::{Call, Control, Facts, Forward, Message, Next, Stepped, View, done, held, refused};
use crate::cases::Comctl32Case;

/// WM_PAINT。
const PAINT: u32 = 0x000F;
/// WM_ERASEBKGND。
const ERASE: u32 = 0x0014;
/// WM_CTLCOLOREDIT。
const CTL_COLOR_EDIT: u32 = 0x0133;
/// NM_CUSTOMDRAW。
const CUSTOM_DRAW: u32 = 0xFFFF_FFF4;
/// TVS_HASLINES と TVS_SHOWSELALWAYS。
const TVS_HASLINES: u32 = 0x0002;
const TVS_SHOWSELALWAYS: u32 = 0x0020;
/// どの DC の切り抜きも覆う幅と高さ。
const WHOLE: i32 = 0x7FFF;

/// 描きかけ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Painting {
    /// 窓。
    hwnd: Hwnd,
    /// 描く DC。
    dc: u32,
    /// BeginPaint で始めたなら、その PAINTSTRUCT。
    began: Option<Vec<u8>>,
    /// 子の番号。
    id: u32,
    /// プログラムの番地の幅。
    word: Word,
    /// クライアントの幅と高さ。
    width: i32,
    height: i32,
    /// 様式。
    style: u32,
    /// 鍵盤の焦点を持つか。
    focused: bool,
    /// 地を消すだけか (WM_ERASEBKGND)。
    erasing: bool,
}

/// 描く項目の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    /// 項目。
    pub item: ItemId,
    /// 名前のバイト。
    pub text: Vec<u8>,
}

/// 描くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    /// 描く DC。
    pub dc: u32,
    /// 名前の書体。
    pub font: u32,
    /// クライアントの大きさ。
    pub client: Client,
    /// 地を塗るブラシ。
    pub brush: u32,
    /// 地の上に描くもの。
    pub draws: Vec<Draw>,
    /// 描く項目の名前。
    pub names: Vec<Name>,
}

/// 描き始めのメッセージか。
pub(super) const fn paints(message: u32) -> bool {
    matches!(message, PAINT | ERASE | 0x0318)
}

/// 親に地のブラシを問う。
fn colour(control: &Control, painting: Painting) -> Stepped {
    let call = Call::Send { to: Forward::Send, hwnd: control.parent, message: CTL_COLOR_EDIT, wparam: painting.dc, lparam: painting.hwnd.0 };
    Ok(Step::Ask(call, Next::Coloured(Box::new(painting))))
}

/// 描くメッセージを受けた。wParam が 0 の WM_PAINT は BeginPaint から。
pub(super) fn start(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let painting = Painting {
        hwnd: message.hwnd,
        dc: message.wparam,
        began: None,
        id: facts.id,
        word: facts.word,
        width: facts.client.width,
        height: facts.client.height,
        style: facts.style,
        focused: facts.focused,
        erasing: message.message == ERASE,
    };
    if painting.dc != 0 {
        return colour(held(state.trees, message.hwnd)?, painting);
    }
    if message.message != PAINT {
        return refused(Comctl32Case::TreeMessage);
    }
    Ok(Step::Ask(Call::BeginPaint(message.hwnd), Next::Began(Box::new(painting))))
}

/// BeginPaint が `dc` と PAINTSTRUCT を返した。
pub(super) fn began(state: View<'_>, mut painting: Painting, dc: u32, block: Vec<u8>) -> Stepped {
    if dc == 0 {
        return refused(Comctl32Case::TreeWindow);
    }
    painting.dc = dc;
    painting.began = Some(block);
    colour(held(state.trees, painting.hwnd)?, painting)
}

/// 名前を含めた描くもの。`draws` が無ければ地だけ。
fn canvas(control: &Control, painting: &Painting, brush: u32, draws: Vec<Draw>) -> Result<Canvas, sake_winapi::step::Halt> {
    let mut names = Vec::new();
    for draw in &draws {
        if let Draw::Label { item, .. } = draw {
            names.push(Name { item: *item, text: name(&control.tree, *item)? });
        }
    }
    Ok(Canvas { dc: painting.dc, font: control.font, client: Client { width: painting.width, height: painting.height }, brush, draws, names })
}

/// 項目の名前。
fn name(tree: &Tree, item: ItemId) -> Result<Vec<u8>, sake_winapi::step::Halt> {
    match tree.node(item).map(|node| &node.content.text) {
        Some(Text::Held(text)) => Ok(text.clone()),
        Some(Text::Asked) => refused(Comctl32Case::TreeItem),
        None => refused(Comctl32Case::TreeMissing),
    }
}

/// 親が地のブラシを返した。WM_ERASEBKGND は塗り、ほかは描き始めを知らせる。
pub(super) fn coloured(state: View<'_>, painting: Painting, brush: u32) -> Stepped {
    let control = held(state.trees, painting.hwnd)?;
    if painting.erasing {
        // WM_ERASEBKGND はクライアントより広く、DC の切り抜きの全体を塗る (guest/treepaint.golden の erase)。
        let canvas = Canvas { client: Client { width: WHOLE, height: WHOLE }, ..canvas(control, &painting, brush, Vec::new())? };
        return Ok(Step::Ask(Call::Draw(Box::new(canvas)), Next::Answer(painting.hwnd, 1)));
    }
    let header = Header { from: painting.hwnd.0, id: painting.id, code: CUSTOM_DRAW, word: painting.word };
    let block = wire::custom_draw(header, Prepaint { dc: painting.dc, width: painting.width, height: painting.height });
    Ok(Step::Ask(Call::Tell { parent: control.parent, id: painting.id, block }, Next::Customised(Box::new(painting), brush)))
}

/// NM_CUSTOMDRAW の描き始めに親が `result` を答えた。
pub(super) fn customised(state: View<'_>, painting: Painting, brush: u32, result: u32) -> Stepped {
    if result != 0 {
        return refused(Comctl32Case::TreeCustomDraw);
    }
    let control = held(state.trees, painting.hwnd)?;
    let font = control.font;
    Ok(Step::Ask(Call::Tall(font), Next::Lettered(Box::new(painting), brush)))
}

/// 書体の高さ `tall` が分かったので描く。
pub(super) fn lettered(state: View<'_>, painting: Painting, brush: u32, tall: i32) -> Stepped {
    let control = held(state.trees, painting.hwnd)?;
    let look = Look {
        client: Client { width: painting.width, height: painting.height },
        lines: painting.style & TVS_HASLINES != 0,
        show_selection: painting.style & TVS_SHOWSELALWAYS != 0,
        focused: painting.focused,
        tall,
    };
    let Ok(draws) = control.tree.paint(look) else {
        return refused(Comctl32Case::TreeItem);
    };
    let canvas = canvas(control, &painting, brush, draws)?;
    Ok(Step::Ask(Call::Draw(Box::new(canvas)), Next::Drawn(Box::new(painting))))
}

/// 描き終えた。BeginPaint で始めたなら EndPaint。
pub(super) fn drawn(painting: Painting) -> Stepped {
    match painting.began {
        Some(block) => Ok(Step::Ask(Call::EndPaint { hwnd: painting.hwnd, block }, Next::Answer(painting.hwnd, 0))),
        None => done(0),
    }
}
