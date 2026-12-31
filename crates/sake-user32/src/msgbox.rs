//! MessageBoxA と MessageBoxW。
//!
//! 箱は #32770 のダイアログで、左から並ぶ押しボタンと本文の Static を子に持つ。寸法と旗の読み方は [`sake_user32_core::msgbox`]。
//! Windows 実機 (guest/msgbox.golden) の欧米版で測った順: 持ち主へ WM_CANCELMODE を送って止め (フォーカスを外してから WM_ENABLE (0))、
//! 活性を箱へ移して既定の押しボタンにフォーカスを置く。閉じるときは持ち主を動かして (WM_ENABLE (1)) 活性とフォーカスを返し、箱を
//! 隠して壊す。
//!
//! W は文字列を既定の ANSI コードページのバイトにして同じ箱を作る。欧米版で幅を測った字は ASCII だけで、どちらの名前でも他の字は
//! 拒むので、二つの違いは読み方と箱と子が Unicode のウィンドウかどうか (guest/msgboxw.golden)。

use crate::seq::Words;
use sake_user32_core::template::Styles;
use sake_geom::{Point, Size};
use sake_user32_core::insets::{fits, placed, shifted};
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::{Flags, Hwnd as Handle};
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use sake::win::{Reply, state};
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::Area;
use sake_user32_core::msgbox::{self as core, Glyph, Kind, Line, Press};

use crate::cases::User32Case;
use crate::control::{self, Control, SystemClass};
use crate::dialog::{self, Modal, Mode, Shape};
use crate::input::{SWP_ZORDER, WM_ACTIVATE, WM_NCACTIVATE, WM_WINDOWPOSCHANGING};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::syscolor::{Color, system_color};
use crate::wintext::title;
use crate::{Encoding, Family, Hwnd, Message, Rect, Role, User, family, needs};
use crate::input::WM_KEYDOWN;
use sake_user32_core::keys::VK_SHIFT;
use kome::ThreadId;

/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "MessageBox";
/// 本文と題名の読める長さの上限 (バイト)。
const TEXT_LIMIT: usize = 4096;
/// 本文の書体の高さ (Segoe UI の 9 ポイントより一段小さい、子の WM_GETFONT の答え)。
const TEXT_FONT: i32 = -11;
/// 題名の幅を測る書体の高さ (非クライアントの寸法の lfMessageFont)。
const CAPTION_FONT: i32 = -12;
/// 箱の様式 (WS_VISIBLE を除く。見せるときに付く)。
const STYLE: u32 = 0x84C8_01C5;
/// [`STYLE`] のうち枠の幅を決める上位の語。
const FRAMED_STYLE: u32 = STYLE & 0xFFFF_0000;
/// 箱の拡張の様式 (WS_EX_DLGMODALFRAME・WS_EX_WINDOWEDGE・WS_EX_CONTROLPARENT)。
const EX_STYLE: u32 = 0x0001_0101;
/// 本文の Static の様式 (WS_CHILD・WS_VISIBLE・WS_GROUP・SS_NOPREFIX・SS_EDITCONTROL)。
const TEXT_STYLE: u32 = 0x5002_2080;
/// 本文の Static の番号。
const TEXT_ID: u32 = 0xFFFF;
/// 押しボタンの様式 (WS_CHILD・WS_VISIBLE・WS_TABSTOP)。
const BUTTON_STYLE: u32 = 0x5001_0000;
/// 一番目のボタンに足す WS_GROUP。
const WS_GROUP: u32 = 0x0002_0000;
/// 既定のボタンに足す BS_DEFPUSHBUTTON。
const BS_DEFPUSHBUTTON: u32 = 0x0001;
/// 子の拡張の様式 (WS_EX_NOPARENTNOTIFY)。
const CHILD_EX_STYLE: u32 = 0x0000_0004;
/// WM_WINDOWPOSCHANGING を持ち主へ返すときの旗 (SWP_NOSIZE・SWP_NOMOVE)。
const SWP_RETURNING: u32 = SWP_ZORDER;

/// 本文の文字の列 `bytes` の、字ごとの幅の並び。
///
/// # 契約
/// - 拒む: 改行 (LF と CR LF) と水平タブの他の制御文字、幅を引けない字なら `End`
/// - 後: 1 字ごとの [`Glyph`] @test(sake::guests msgbox::the_default_host_matches_windows)
fn glyphs(ctx: &Ctx<'_, '_, User>, dc: Hgdi, bytes: &[u8]) -> Result<Vec<Glyph>, End> {
    let mut found = Vec::with_capacity(bytes.len());
    let mut rest = bytes.iter().peekable();
    while let Some(&byte) = rest.next() {
        let glyph = match byte {
            b'\r' if rest.peek() == Some(&&b'\n') => continue,
            b'\n' => Glyph::Break,
            b'\t' => Glyph::Tab,
            byte if byte.is_ascii_control() => return Err(unsupported(API, User32Case::ControlTextMarks)),
            byte => {
                let width = needs::text_letter(ctx, API, dc.0, u16::from(byte))?;
                if byte == b' ' { Glyph::Blank(width) } else { Glyph::Letter(width) }
            }
        };
        found.push(glyph);
    }
    Ok(found)
}

/// フォント `font` を選んだ DC で `measure` する。
///
/// # 契約
/// - 拒む: `measure` の拒むもの、DC を作れなければ `Limit(Objects)`
/// - 後: `measure` の答え。DC は残さない @test(sake::guests msgbox::the_default_host_matches_windows) @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `measure` の失敗
pub(super) fn measured<T>(ctx: &mut Ctx<'_, '_, User>, font: Hgdi, measure: impl FnOnce(&mut Ctx<'_, '_, User>, Hgdi) -> Result<T, End>) -> Result<T, End> {
    let dc = needs::buffer(ctx, (1, 1))?;
    needs::select_font(ctx, dc, font.0);
    let found = measure(ctx, dc);
    needs::discard_dc(ctx, dc);
    found
}

/// 本文 `text` を箱の幅で折った行と、タブ以外の字の幅の並び。
///
/// # 契約
/// - 拒む: [`glyphs`] の拒むもの、折れない文字があれば `End`
/// - 後: 行の並び (空の本文は空) @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測るための DC を作った後で止まる
fn lines_of(ctx: &mut Ctx<'_, '_, User>, font: Hgdi, text: &[u8]) -> Result<(Vec<Glyph>, Vec<Line>), End> {
    measured(ctx, font, |ctx, dc| {
        let (glyphs, lines, _) = folded(ctx, dc, text)?;
        Ok((glyphs, lines))
    })
}

/// DC `dc` の書体で本文を折り返した、字の幅と行とタブの間隔。
///
/// # 契約
/// - 拒む: 幅を測れない字、折り返せない本文
/// - 後: [`core::wrap`] の行。タブの間隔は平均の幅の 8 倍 @test(sake::guests msgbox::the_default_host_matches_windows)
fn folded(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8]) -> Result<(Vec<Glyph>, Vec<Line>, i32), End> {
    let glyphs = glyphs(ctx, dc, text)?;
    let average = needs::text_cell(ctx, API, dc.0)?.1;
    let tab = core::tab_width(average).ok_or(state("タブの幅"))?;
    let lines = core::wrap(&glyphs, tab).ok_or(unsupported(API, User32Case::ControlTextLargerThanControl))?;
    Ok((glyphs, lines, tab))
}

/// 文字列の引数 `addr` を、既定の ANSI コードページのバイトとして読む。
///
/// # 契約
/// - 拒む: 読めない、長すぎる、既定の ANSI コードページにできない文字列なら `End`
/// - 後: 終わりの 0 を含めないバイト @test(sake::guests msgbox::the_default_host_matches_windows) @test(sake::guests msgboxw::the_default_host_matches_windows)
pub(crate) fn read(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, addr: Va) -> Result<Vec<u8>, End> {
    let unreadable = || unsupported(API, User32Case::UnreadableName);
    let too_long = || unsupported(API, User32Case::ControlTextTooLong);
    let process = ctx.process();
    match encoding {
        Encoding::Ansi => abi::read_c_string(process, ctx.env(), addr, TEXT_LIMIT).map_err(|_| unreadable())?.ok_or_else(too_long),
        Encoding::Wide => {
            let wide = abi::read_wide(process, ctx.env(), addr, TEXT_LIMIT).map_err(|_| unreadable())?.ok_or_else(too_long)?;
            crate::wintext::ansi(ctx, API, &wide)
        }
    }
}

/// 持ち主にするウィンドウ (子なら一番上の親)。
///
/// # 契約
/// - 拒む: 無い、止まっている、他のスレッドの持ち主なら `DialogOwner`
/// - 後: 0 なら `None`、他は一番上の親 @test(sake::guests msgbox::the_default_host_matches_windows)
fn owner_of(ctx: &Ctx<'_, '_, User>, owner: u32) -> Result<Option<Hwnd>, End> {
    if owner == 0 {
        return Ok(None);
    }
    let refused = || unsupported(API, User32Case::DialogOwner);
    let top = dialog::owner::top_of(ctx, Hwnd(owner));
    let window = ctx.dll().window(top.0).ok_or_else(refused)?;
    if window.thread != ctx.at().thread || window.style & family::WS_DISABLED != 0 {
        return Err(refused());
    }
    Ok(Some(top))
}

/// 画素の長方形を、左上 `origin` の画面の座標にする。
const fn place(origin: (i32, i32), area: core::Area) -> Rect {
    let corner = shifted(Point { x: origin.0, y: origin.1 }, Point { x: area.x, y: area.y });
    placed(corner, Size { width: area.width, height: area.height })
}

/// 子のウィンドウを足す。
fn child(ctx: &mut Ctx<'_, '_, User>, instance: u32, parent: Hwnd, class: SystemClass, (style, id, window): (u32, u32, Rect), text: &[u8], control: Control) -> Result<Hwnd, End> {
    let text = title(ctx, text)?;
    let shape = Shape {
        class, style, ex_style: CHILD_EX_STYLE, window, client: window, text,
        family: Family::Child { parent, id }, role: Role::Control(control),
    };
    dialog::insert(ctx, instance, shape)
}

/// 番地で渡した本文と題。題の NULL は `None`。
///
/// # 契約
/// - 拒む: 本文が NULL、[`read`] の拒むもの
/// - 後: 本文と題のバイト @test(sake::guests msgbox::the_default_host_matches_windows)
pub(crate) fn pointed(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (text, caption): (Va, Va)) -> Result<Texts, End> {
    if text.get() == 0 {
        return Err(unsupported(API, User32Case::UnreadableName));
    }
    let body = read(ctx, encoding, text)?;
    let caption = if caption.get() == 0 { None } else { Some(read(ctx, encoding, caption)?) };
    Ok((body, caption))
}

/// 本文と題。
pub(crate) type Texts = (Vec<u8>, Option<Vec<u8>>);

/// MessageBoxA と MessageBoxW。
///
/// # 契約
/// - 拒む: 測っていない旗、日本語版のコードページ、持ち主 ([`owner_of`])、本文が NULL、読めないか長すぎる文字列、作業の領域より大きい箱なら `End`
/// - 後: 箱を作って見せ、モーダルの輪に入る。閉じた押しボタンの番号を返す @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — フォントか窓を作った後で止まる
/// - 順序: 文字列を読む → 寸法を決める → 箱と子を作る → 持ち主を止める → 活性を移す → 描く → 輪
pub(crate) fn message_box(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (owner, flags): (Handle, Flags), texts: impl FnOnce(&mut Ctx<'_, '_, User>) -> Result<Texts, End>) -> Result<Reply, End> {
    let flags = flags.0;
    let kind = core::kind(flags).ok_or(unsupported(API, User32Case::MessageBoxFlags))?;
    if ctx.core().code_page != CodePage::Western {
        return Err(unsupported(API, User32Case::MessageBoxCodePage));
    }
    let owner = owner_of(ctx, owner.0)?;
    let (body, caption) = texts(ctx)?;
    let caption = caption.absent(Absent::Omitted, b"Error".to_vec());

    let code_page = ctx.core().code_page;
    let font = ctx.under_mut().message_font(TEXT_FONT, code_page).ok_or(End::Limit(kome::Resource::Objects))?;
    let (_, lines) = lines_of(ctx, font, &body)?;
    let caption_font = ctx.under_mut().message_font(CAPTION_FONT, code_page).ok_or(End::Limit(kome::Resource::Objects))?;
    let caption_width = measured(ctx, caption_font, |ctx, dc| {
        let letters = caption.iter().map(|&byte| needs::text_letter(ctx, API, dc.0, u16::from(byte)));
        letters.sum::<Result<i32, End>>()
    })?;
    needs::delete_font(ctx, caption_font);
    let widest = lines.iter().map(|line| line.width).max().absent(Absent::Empty, 0);
    let count = i32::try_from(lines.len()).map_err(|_| state("行の数"))?;
    let layout = core::layout(core::Measured { text: widest, lines: count, caption: caption_width }, kind.count()).ok_or(unsupported(API, User32Case::DialogLargerThanWorkArea))?;

    let insets = crate::frame::insets(API, crate::frame::era(API, ctx.core())?, Styles { style: FRAMED_STYLE, ex_style: crate::frame::WS_EX_WINDOWEDGE }, false)?;
    let outer = insets.outer(Size { width: layout.width, height: layout.height });
    let screen = ctx.dll().desktop.screen();
    let work = crate::spi::work_area(screen).ok_or(state("作業の領域"))?;
    let room = core::room(work);
    if !fits(outer, work) {
        return Err(unsupported(API, User32Case::DialogLargerThanWorkArea));
    }
    let (left, top) = core::origin(room, &layout).ok_or(state("箱の左上"))?;
    let window = placed(Point { x: left, y: top }, outer);
    let client = insets.inner(window);
    let instance = 0;
    let default = kind.buttons.get(kind.default).ok_or(state("既定のボタン"))?;
    let modal = Modal { font: font.0, units: (core::BASE_X, core::BASE_Y), def_id: default.answer, def_chosen: true, focus: None, ended: None, mode: Mode::Modal, wide: encoding == Encoding::Wide, owner, idle_told: false };
    let shape = Shape {
        class: SystemClass::Dialog, style: STYLE, ex_style: EX_STYLE, window, client, text: title(ctx, &caption)?,
        family: owner.map(|owner| Family::Owned { owner }).absent(Absent::Omitted, Family::Top), role: Role::Dialog(modal),
    };
    let hwnd = dialog::insert(ctx, instance, shape)?;
    ctx.dll_mut().message_boxes.insert(hwnd, flags);
    if encoding == Encoding::Wide {
        dialog::adopt_wide_proc(ctx, hwnd)?;
    }

    let origin = (client.left, client.top);
    let mut buttons = Vec::new();
    for (index, button) in kind.buttons.iter().enumerate() {
        let area = layout.buttons.get(index).copied().flatten().ok_or(state("ボタンの場所"))?;
        let is_default = index == kind.default;
        let style = BUTTON_STYLE | if index == 0 { WS_GROUP } else { 0 } | if is_default { BS_DEFPUSHBUTTON } else { 0 };
        let control = Control::new(control::Kind::PushButton { default: is_default }, font.0);
        buttons.push(child(ctx, instance, hwnd, SystemClass::Button, (style, button.id, place(origin, area)), button.label.as_bytes(), control)?);
    }
    let control = Control::new(control::Kind::MessageText, font.0);
    let text = child(ctx, instance, hwnd, SystemClass::Static, (TEXT_STYLE, TEXT_ID, place(origin, layout.text)), &body, control)?;
    let focus = buttons.get(kind.default).copied().ok_or(state("既定のボタン"))?;
    open(ctx, hwnd, owner, focus, &buttons, text)
}

/// MessageBoxA。
///
/// # 契約
/// - 後: [`message_box`] の ANSI 版 @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`message_box`] の失敗
fn message_box_a(ctx: &mut Ctx<'_, '_, User>, (owner, text, caption, flags): (Handle, Va, Va, Flags)) -> Result<Reply, End> {
    message_box(ctx, Encoding::Ansi, (owner, flags), |ctx| pointed(ctx, Encoding::Ansi, (text, caption)))
}

/// MessageBoxW。
///
/// # 契約
/// - 後: [`message_box`] の Unicode 版 @test(sake::guests msgboxw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`message_box`] の失敗
fn message_box_w(ctx: &mut Ctx<'_, '_, User>, (owner, text, caption, flags): (Handle, Va, Va, Flags)) -> Result<Reply, End> {
    message_box(ctx, Encoding::Wide, (owner, flags), |ctx| pointed(ctx, Encoding::Wide, (text, caption)))
}

/// 持ち主を止め、活性とフォーカスを箱へ移して描く列。
///
/// # 契約
/// - 後: 列を始め、終われば輪へ @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
fn open(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, owner: Option<Hwnd>, focus: Hwnd, buttons: &[Hwnd], text: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = Vec::new();
    if let Some(owner) = owner {
        // MessageBox の持ち主には、フォーカスを失っても IMN_CLOSESTATUSWINDOW が届かない (guest/msgbox.golden)。
        ctx.dll_mut().marks.set_ime_status_open(owner, false);
        steps.extend([
            Step::Send(Send::values(owner, Words { message: family::WM_CANCELMODE, wparam: 0, lparam: 0 })),
            Step::Unfocus,
            Step::Effect(Effect::Disabled { hwnd: owner, disabled: true }),
            Step::Send(Send::values(owner, Words { message: family::WM_ENABLE, wparam: FALSE, lparam: 0 })),
        ]);
    }
    let previous = ctx.dll().desktop.activation.active().filter(|active| ctx.dll().window(active.0).is_some_and(|window| window.thread == thread));
    let behind = ctx.dll().desktop.activation.behind();
    let tell = |hwnd, message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    if let Some(previous) = previous {
        steps.extend(crate::input::handed_over(previous));
    }
    let children: Vec<Hwnd> = buttons.iter().copied().chain([text]).collect();
    steps.push(Step::Effect(Effect::ShowFamily(hwnd)));
    steps.extend(children.iter().map(|child| Step::Effect(Effect::Expose(*child))));
    steps.push(Step::Effect(if behind { Effect::ActivateBehind(hwnd) } else { Effect::Activate(hwnd) }));
    steps.push(tell(hwnd, WM_NCACTIVATE, Param::Value(u32::from(!behind)), Param::Value(0), Check::Nothing));
    steps.push(tell(hwnd, WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing));
    steps.push(Step::Focus(focus));
    steps.extend(dialog::painted(hwnd, &children));
    seq::run(ctx, thread, steps, Done::ModalBegin(hwnd))
}

/// 箱 `hwnd` を答え `answer` で終える列: 持ち主を動かして活性を返し、箱を隠す。壊すのは輪。
///
/// # 契約
/// - 拒む: 箱でないウィンドウなら内部の不変条件の違反
/// - 後: 終わっていなければ答えを覚えて列を始め、終わっていれば何もしない @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
/// - 順序: WM_ENABLE (1) → WM_WINDOWPOSCHANGING → WM_NCACTIVATE (0) → WM_ACTIVATE (1) → 隠す
pub(crate) fn close(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, answer: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let modal = dialog::modal_mut(ctx.dll_mut(), hwnd)?;
    if modal.ended.is_some() {
        return Ok(Reply::Return(0));
    }
    *modal = modal.ended_with(sake::win::step::MessageAnswer::short(answer));
    let owner = modal.owner.take();
    let mut steps = dialog::owner::enable_steps(owner);
    if let Some(owner) = owner {
        let pos = Param::Pos(WindowPos { hwnd: owner, after: 0, rect: [0; 4], flags: SWP_RETURNING });
        let tell = |message, wparam, lparam, check| Step::Send(Send { hwnd: owner, message, wparam, lparam, check });
        steps.push(tell(WM_WINDOWPOSCHANGING, Param::Value(0), pos, Check::Nothing));
        steps.push(Step::Effect(Effect::Activate(owner)));
        // 持ち主の受ける wParam は 0 (guest/msgbox.golden)。
        steps.push(tell(WM_NCACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing));
        steps.push(tell(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing));
    }
    steps.push(Step::Effect(Effect::Hide(hwnd)));
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 箱 `hwnd` の輪が取り出したキーのメッセージ `message`。
///
/// # 契約
/// - 拒む: Alt と組のキー、ボタンのアクセスキーの文字、Ctrl・Shift の付かない移動の他の測っていない形なら `End`
/// - 後: Enter はフォーカスのボタンの、Esc は IDCANCEL の WM_COMMAND を箱へ送り、Tab と矢印は既定とフォーカスを隣のボタンへ移し、他は宛先へ配る。戻れば輪の次 @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 送り始めた後で止まる
pub(crate) fn key(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if matches!(message.message, WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR) {
        return Err(unsupported(API, User32Case::ModalKeyboard));
    }
    let action = if message.message == WM_KEYDOWN {
        let kind = ctx.dll().message_boxes.get(&hwnd).copied().and_then(core::kind).ok_or(state("箱の旗が無い"))?;
        let shift = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.down(VK_SHIFT));
        core::press(&kind, crate::message::words(API, message)?.wparam, shift)
    } else {
        Press::Pass
    };
    let buttons: Vec<Hwnd> = ctx.dll().windows.descendants(hwnd)
        .into_iter()
        .filter(|child| matches!(ctx.dll().roles.of(*child), Role::Control(Control { kind: control::Kind::PushButton { .. }, .. })))
        .collect();
    let focus = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd());
    let at = buttons.iter().position(|&button| focus == Some(button));
    let id_of = |ctx: &Ctx<'_, '_, User>, button: Hwnd| match ctx.dll().window(button.0).map(|window| window.family) {
        Some(Family::Child { id, .. }) => Some(id),
        Some(Family::Top | Family::Owned { .. }) | None => None,
    };
    let command = |id, from: u32| Step::Send(Send::values(hwnd, Words { message: crate::accel::WM_COMMAND, wparam: id, lparam: from }));
    let steps = match action {
        Press::Letter => return Err(unsupported(API, User32Case::ModalKeyboard)),
        Press::Pass => return dialog::modal::dispatch_to(ctx, thread, hwnd, message),
        Press::Enter => {
            let button = at.and_then(|at| buttons.get(at).copied()).ok_or(unsupported(API, User32Case::DialogFocusElsewhere))?;
            vec![command(id_of(ctx, button).ok_or(state("ボタンの番号"))?, button.0)]
        }
        Press::Cancel => vec![command(IDCANCEL, 0)],
        Press::Move(way) => {
            let at = at.ok_or(unsupported(API, User32Case::DialogFocusElsewhere))?;
            let from = buttons.get(at).copied().ok_or(state("フォーカスのボタン"))?;
            let to = core::beside(&buttons, at, way).ok_or(state("隣のボタン"))?;
            let default = |button, value| [Step::Effect(Effect::Default { hwnd: button, default: value }), Step::Effect(Effect::Invalidate(button))];
            default(from, false).into_iter().chain(default(to, true)).chain([Step::Focus(to)]).collect()
        }
    };
    seq::run(ctx, thread, steps, Done::Modal(hwnd))
}

/// 箱 `hwnd` の DefDlgProcA の既定の処理のうち、箱だけのもの。他は `None`。
///
/// # 契約
/// - 後: WM_COMMAND (BN_CLICKED) はボタンの番号の答えで、WM_CLOSE は Esc の答えで閉じる (無ければ閉じない)。背景は上が白で下の帯が 3D の面の色。本文の色は白 @test(sake::guests msgbox::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(crate) fn default(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: Kind, message: u32, wparam: u32) -> Result<Option<Reply>, End> {
    match message {
        crate::accel::WM_COMMAND => {
            let found = core::clicked(wparam).and_then(|id| kind.buttons.iter().find(|button| button.id == id));
            match found {
                Some(button) => close(ctx, hwnd, button.answer).map(Some),
                None => Ok(Some(Reply::Return(0))),
            }
        }
        crate::api::WM_CLOSE => match kind.escape() {
            Some(answer) => close(ctx, hwnd, answer).map(Some),
            None => Ok(Some(Reply::Return(0))),
        },
        crate::defproc::WM_ERASEBKGND => {
            let (width, height) = ctx.dll().window(hwnd.0).ok_or(state("箱が無い"))?.client().size();
            let (width, height) = (i64::from(width), i64::from(height));
            let split = core::split(height);
            let ops = [
                Op::Fill(Area { left: 0, top: 0, right: width, bottom: split }, system_color(Color::Window.index())),
                Op::Fill(Area { left: 0, top: split, right: width, bottom: height }, system_color(Color::Face3d.index())),
            ];
            Ok(Some(Reply::Return(TRUE))).and_then(|reply| {
                needs::draw_look(ctx, Hgdi(wparam), &ops)?;
                Ok(reply)
            })
        }
        WM_CTLCOLORSTATIC => {
            let white = Color::Window.index();
            needs::set_dc_colors(ctx, Hgdi(wparam), system_color(Color::WindowText.index()), system_color(white));
            Ok(Some(Reply::Return(needs::system_brush(ctx, white))))
        }
        _ => Ok(None),
    }
}

/// WM_SYSKEYDOWN。
const WM_SYSKEYDOWN: u32 = 0x0104;
/// WM_SYSKEYUP。
const WM_SYSKEYUP: u32 = 0x0105;
/// WM_SYSCHAR。
const WM_SYSCHAR: u32 = 0x0106;
/// IDCANCEL。
const IDCANCEL: u32 = 2;

/// WM_CTLCOLORSTATIC。
const WM_CTLCOLORSTATIC: u32 = 0x0138;

/// 本文の Static `hwnd` を DC `dc` に、色のブラシ `brush` の上に描く。
///
/// # 契約
/// - 拒む: [`glyphs`] の拒むもの
/// - 後: 全体を `brush` で塗り、箱と同じ折り方の行を上から 13 画素ずつ描く @test(sake::guests msgbox::the_default_host_matches_windows)
pub(crate) fn paint_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, text: &[u8], brush: u32) -> Result<(), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("本文の Static が無い"))?;
    let (width, height) = window.client().size();
    let (_, lines, tab) = folded(ctx, dc, text)?;
    // [`glyphs`] は CR LF の CR を捨てるので、描く字の並びからも捨てる。
    let letters = without_returns(text);
    let mut ops = vec![Op::Brush(Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) }, Hgdi(brush))];
    let color = system_color(Color::WindowText.index());
    for (row, line) in lines.iter().enumerate() {
        let top = core::line_top(i64::try_from(row).map_err(|_| state("行の番号"))?);
        let mut x = 0;
        let mut run = Vec::new();
        let mut start = 0;
        for at in line.start..line.end {
            let letter = *letters.get(at).ok_or(state("行の字の位置"))?;
            if letter == b'\t' {
                if !run.is_empty() {
                    ops.push(Op::Text((start, top), std::mem::take(&mut run), color, Smoothing::Font));
                }
                x = core::tab_stop(core::Step { x, by: i64::from(tab) });
                continue;
            }
            if run.is_empty() {
                start = x;
            }
            run.push(letter);
            x = core::past(core::Step { x, by: needs::text_size(ctx, dc, &[letter])?.width });
        }
        if !run.is_empty() {
            ops.push(Op::Text((start, top), run, color, Smoothing::Font));
        }
    }
    needs::draw_look(ctx, dc, &ops)
}

/// MessageBoxA と MessageBoxW の API の表。
pub static APIS: [sake::win::api::Api; 2] = [
    row!(User32, "MessageBoxA", message_box_a, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "MessageBoxW", message_box_w, crate::frame::FirstUse::BOTH, loads Unmeasured),
];

/// 本文から CR LF の CR を除いた字の並び。
///
/// # 契約
/// - 後: 次が LF である CR だけを除いた並び @test(sake::guests msgbox::the_default_host_matches_windows)
fn without_returns(text: &[u8]) -> Vec<u8> {
    let mut letters = Vec::with_capacity(text.len());
    let mut bytes = text.iter().peekable();
    while let Some(&byte) = bytes.next() {
        if byte != b'\r' || bytes.peek() != Some(&&b'\n') {
            letters.push(byte);
        }
    }
    letters
}
