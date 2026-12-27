//! CreateWindowExA・CreateWindowExW: クラスを引き、親の無いウィンドウを作り始め ([`create_top`])、作成のメッセージの戻りごとに続ける ([`create_step`])。
//! 子のウィンドウは [`super::child`]、システムのクラスの親の無いウィンドウは [`super::control`] が作る。

use sake_user32_core::template::Styles;
use sake::guest::Va;
use sake::win::args::{Coord, Flags, Hinstance, Hmenu, Param};
use super::api::{SIZE_RESTORED, SYSTEM_CLASSES, WM_CREATE, WM_GETMINMAXINFO, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_SIZE, module_class, send};
use super::class::{self, require_encoding};
use super::{Encoding, Hwnd, Life, Rect, Window, class_key};
use sake::end::End;
use sake::win::api::unsupported;
use crate::then::UserThen;
use sake::win::callback::Arg;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use kome::ThreadId;
use sake_save::Save;

/// CreateWindowExA が送るメッセージ (送る順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum CreateStep {
    /// WM_GETMINMAXINFO (重なるウィンドウだけ。WM_NCCREATE の前に送る)。
    #[save(1)]
    MinMax,
    /// WM_NCCREATE。
    #[save(2)]
    NcCreate,
    /// WM_NCCALCSIZE。
    #[save(3)]
    NcCalcSize,
    /// WM_CREATE。
    #[save(4)]
    Create,
    /// WM_SIZE。
    #[save(5)]
    Size,
    /// WM_MOVE。
    #[save(6)]
    Move,
}

/// CreateWindowExA・CreateWindowExW の引数 (拡張の様式・クラス・題名・様式・x・y・幅・高さ・親・メニュー・モジュール・渡す値)。
type Creation = (Flags, Va, Va, Flags, Coord, Coord, Coord, Coord, Hwnd, Hmenu, Hinstance, Param);

/// CREATESTRUCTA に入れる作成の引数: `args` の位置を決めた長方形 `rect` の左上に、拡張の様式を
/// 決めた `ex_style` にしたもの (Windows 実機: 様式と大きさは渡したまま)。
///
/// # 契約
/// - 後: x・y を `rect` の左上、拡張の様式を `ex_style` にし、他はそのままの引数 @test(the_frame_scenario_translated_matches_windows)
const fn created(args: [u32; 12], rect: Rect, ex_style: u32) -> [u32; 12] {
    let [_, class, name, style, _, _, cx, cy, parent, menu, instance, param] = args;
    [ex_style, class, name, style, rect.left.cast_unsigned(), rect.top.cast_unsigned(), cx, cy, parent, menu, instance, param]
}

/// CREATESTRUCTA の 48 バイト。
pub(super) fn create_struct(args: &[u32; 12]) -> Vec<u8> {
    let [ex_style, class, name, style, x, y, cx, cy, parent, menu, instance, param] = *args;
    sake::guest::le_bytes(&[param, instance, menu, parent, cy, cx, y, x, style, name, class, ex_style])
}

/// # 契約
/// - 拒む: [`create_window_ex`] の拒むもの
/// - 後: [`create_window_ex`] の A 版 @test(sake::guests createerr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create_window_ex`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, Creation) -> Result<Reply, End>)]
pub(super) fn create_window_ex_a(ctx: &mut Ctx<'_, '_, User>, args: Creation) -> Result<Reply, End> {
    create_window_ex(ctx, Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`create_window_ex`] の拒むもの
/// - 後: [`create_window_ex`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create_window_ex`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, Creation) -> Result<Reply, End>)]
pub(super) fn create_window_ex_w(ctx: &mut Ctx<'_, '_, User>, args: Creation) -> Result<Reply, End> {
    create_window_ex(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 拒む: 持ち主 (重なるウィンドウのデスクトップは除く) を渡す W 版 (Windows で測っていない)、[`create_top`]・[`super::child::create`]・[`super::richedit::create_child`]・[`super::control::child::create_child`] の拒むもの、[`owner_of`] の拒む持ち主なら `End`。クラスの名前を読めなければ access violation
/// - 後: 親か持ち主を渡さないか、デスクトップを親にした重なるウィンドウ (CREATESTRUCT の親は渡したまま。guest/widewin.golden) なら持ち主の無いウィンドウ、渡せば、ダイアログの子の RichEdit か、WS_CHILD があれば子のコントロールか子のウィンドウ、無ければ持ち主のあるウィンドウを作り始める @test(sake::guests createerr::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @test(sake::guests childwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読んだ後か、[`create_top`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Creation) -> Result<Reply, End>)]
fn create_window_ex(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (ex_style, class, title, style, x, y, cx, cy, parent, menu, instance, param): Creation) -> Result<Reply, End> {
    let at = ctx.at();
    let api = encoding.create_window();
    super::msg::ensure_queue_in(ctx, at.thread)?;
    let args = [ex_style.0, class.get(), title.get(), style.0, x.0.cast_unsigned(), y.0.cast_unsigned(), cx.0.cast_unsigned(), cy.0.cast_unsigned(), parent.0, menu.0, instance.0, param.0];
    let [_, class_name, _, style, _, _, _, _, parent, _, instance, _] = args;
    if parent != 0 && !(parent == super::desktop::DESKTOP && style & (super::frame::WS_POPUP | super::family::WS_CHILD) == 0) {
        if encoding == Encoding::Wide {
            if style & super::family::WS_CHILD != 0 {
                return super::child::create(ctx, encoding, args);
            }
            return Err(unsupported(api, User32Case::WideParentOrOwner));
        }
        // ゲストのクラスに無い名前: ダイアログの子に作る RichEdit (riched32 を読み込んだ後) と、子に作る STATIC・BUTTON。
        let system = match class::class_name(ctx, api, encoding, class_name)? {
            Ok(Ok(text)) => {
                let key = class_key(text);
                if ctx.dll().find_class(&key, instance).is_some() { None } else { Some(key) }
            }
            Ok(Err(_)) => None,
            Err(reply) => return Ok(reply),
        };
        if let Some(class) = system.as_deref().and_then(|key| super::richedit::present(ctx, key)) {
            return super::richedit::create_child(ctx, args, class);
        }
        if style & super::family::WS_CHILD == 0 {
            let owner = owner_of(ctx.dll(), at.thread, parent).map_err(|case| unsupported(api, case))?;
            return create_top(ctx, encoding, args, super::Family::Owned { owner });
        }
        if system.as_deref() == Some(super::inherited::tab::CLASS_KEY) && super::needs::comctl32_loaded(ctx) {
            return super::inherited::tab::create_window(ctx, args);
        }
        if system.as_deref() == Some(super::inherited::listview::CLASS_KEY) && super::needs::comctl32_loaded(ctx) {
            return super::inherited::listview::create_window(ctx, args);
        }
        return match system.as_deref().and_then(super::control::child::class_of) {
            Some(class) => super::control::child::create_child(ctx, args, &class),
            None => super::child::create(ctx, encoding, args),
        };
    }
    create_top(ctx, encoding, args, super::Family::Top)
}

/// CreateWindowExA が名前で引いたクラス。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CreationClass {
    /// ゲストが関数と同じ文字種で登録したクラス (のアトム)。
    Guest(u16),
    /// システムのクラス (大文字にした名前。アトムで引いたものは空)。
    System(Vec<u8>),
    /// 無いクラス。
    Missing,
}

/// CreateWindowExA の文字種 `encoding` のクラスの名前かアトム `class_name` を、モジュール `instance` のクラスとして引く。
///
/// # 契約
/// - 拒む: 関数と文字種の違うクラス、[`module_class`]・[`class::class_name`] の拒む名前なら `End`
/// - 後: システムのクラスの名前か 0xC000 より小さいアトムなら `System`、ゲストのクラスならそのアトム、どちらも無ければ `Missing`。名前を読めなければ access violation を上げる答え @test(sake::guests createerr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, u32, u32) -> Result<Result<CreationClass, Reply>, End>)]
pub(super) fn creation_class(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, class_name: u32, instance: u32) -> Result<Result<CreationClass, Reply>, End> {
    let api = encoding.create_window();
    let atom = match class::class_name(ctx, api, encoding, class_name)? {
        Ok(Ok(text)) => {
            let key = class_key(text);
            if SYSTEM_CLASSES.contains(&key.as_slice()) {
                return Ok(Ok(CreationClass::System(key)));
            }
            module_class(ctx, api, &key, instance)?
        }
        Ok(Err(atom)) if atom < super::FIRST_ATOM => return Ok(Ok(CreationClass::System(Vec::new()))),
        Ok(Err(atom)) => Some(atom),
        Err(reply) => return Ok(Err(reply)),
    };
    let Some(class) = atom.and_then(|atom| ctx.dll().local.classes.get(&atom)) else {
        return Ok(Ok(CreationClass::Missing));
    };
    require_encoding(api, encoding, class.encoding)?;
    Ok(Ok(CreationClass::Guest(class.atom)))
}

/// クラス `atom` のウィンドウを一つ数え、新しいウィンドウの番号・手続き・追加のバイトの数を返す。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `Limit`。クラスが無ければ内部の不変条件の違反
/// - 後: クラスのウィンドウの数を足し、使った印を付けて、上の答え @test(sake::guests createerr::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 数を足した後で番号が尽きる
#[flux_rs::spec(fn(&mut User, u16) -> Result<(Hwnd, u32, u32), End>)]
pub(super) fn enlist(user: &mut User, atom: u16) -> Result<(Hwnd, u32, u32), End> {
    let class = user.local.classes.get_mut(&atom).ok_or(state("引いたクラスが無い"))?;
    class.windows = class.windows.created();
    let (proc_addr, extra) = (class.proc_addr, class.window_extra);
    let hwnd = user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok((hwnd, proc_addr, extra))
}

/// CreateWindowExA に渡した持ち主 `parent` (0 でない) の、持ち主になるウィンドウ。
///
/// # 契約
/// - 拒む: 無いウィンドウ・デスクトップ・メッセージだけのウィンドウの親 (HWND_MESSAGE)・子のウィンドウ・別のスレッドのウィンドウ・作成か破棄の途中のウィンドウ (Windows で測っていない) ならその場合
/// - 後: 呼んだスレッドの生きた親の無いウィンドウ @test(sake::guests ownedpop::the_default_host_matches_windows)
fn owner_of(user: &User, thread: ThreadId, parent: u32) -> Result<Hwnd, User32Case> {
    let window = user.window(parent).ok_or(User32Case::MissingOwner)?;
    if window.thread != thread {
        return Err(User32Case::OtherThreadOwner);
    }
    if !super::family::listed(window.family) {
        return Err(User32Case::ChildOwner);
    }
    match window.life {
        Life::Alive => Ok(Hwnd(parent)),
        Life::Unborn | Life::Creating | Life::Destroying | Life::Freeing => Err(User32Case::OwnerNotAlive),
    }
}

/// 親の無いウィンドウを家族の位置 `family` (持ち主の無いものか、あるもの) に作る。
///
/// # 契約
/// - 拒む: 関数と文字種の違うクラス、W 版の Static、[`super::frame::placement`] の拒む様式・位置・大きさ、[`entry_error`] の拒むもの、ゲストのクラスに無い今在る RichEdit のクラスの名前、メニューでないハンドル・他のウィンドウのメニュー、[`super::menu::resource::load_class_menu`] の拒むクラスのメニュー、他のウィンドウのあるスレッドのモジュールに無いクラスのメニュー、システムのウィンドウクラス、256 バイトを超える名前なら `End`。ウィンドウの番号が尽きれば `Limit`。読めなければ access violation
/// - 後: クラスが無ければ ERROR_CANNOT_FIND_WND_CLASS で 0。他はクラスのウィンドウの数を足し、(メニューを渡さずクラスにメニューの名前があれば、モジュールに在るそのメニューを新しく作って持たせ、無ければメニューを持たせず、) 作成の途中のウィンドウを登録して、[`entry_error`] の最後のエラーを書き、重なるウィンドウには WM_GETMINMAXINFO、ポップアップには WM_NCCREATE を送る @test(sake::guests createerr::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスのメニューを作った後か、クラスのウィンドウの数を足した後で、ウィンドウの番号が尽きるか、最後のエラーを書くか、手続きが無いと分かって止まる
/// - 順序: クラスの数を足してからウィンドウを登録し、その後で最初のメッセージを送る
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, [u32; 12], super::Family) -> Result<Reply, End>)]
fn create_top(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, args: [u32; 12], family: super::Family) -> Result<Reply, End> {
    let at = ctx.at();
    let api = encoding.create_window();
    let [ex_style, class_name, title, style, x, y, cx, cy, _parent, menu, instance, _param] = args;
    let screen = ctx.dll().desktop.screen();
    let desk = super::frame::Desk { area: super::spi::area(screen), cascade: ctx.dll().desktop.cascade };
    let placement = super::frame::placement(api, Styles { style, ex_style }, super::frame::Given { x, y, cx, cy }, desk)?;
    // WS_VISIBLE で作るポップアップは、形ごとに持ち主の有無が決まる (guest/createvis.golden・showpopup.golden)。
    if placement.visible {
        let (width, height) = placement.rect.size();
        let shape = super::frame::visible_popup(placement.style, sake_geom::Size { width, height });
        let owned = super::family::owner(family).is_some();
        if shape != Some(if owned { super::frame::VisiblePopup::Owned } else { super::frame::VisiblePopup::Unowned }) {
            return Err(unsupported(api, User32Case::UnmeasuredVisiblePopup));
        }
    }
    if menu != 0 {
        if ctx.dll().menus.get(menu).is_none() {
            return Err(unsupported(api, User32Case::NotMenuHandle));
        }
        if ctx.dll().windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu)) {
            return Err(unsupported(api, User32Case::OtherWindowMenu));
        }
    }
    let atom = match creation_class(ctx, encoding, class_name, instance)? {
        Ok(CreationClass::Guest(atom)) => atom,
        Ok(CreationClass::System(key)) if encoding == Encoding::Ansi && key == b"STATIC" && super::family::owner(family).is_none() && menu == 0 => {
            ctx.dll_mut().desktop.cascade = placement.cascade;
            return super::control::create_top_static(ctx, placement, style, ex_style, title, instance);
        }
        Ok(CreationClass::System(_)) => return Err(unsupported(api, User32Case::SystemClass)),
        Ok(CreationClass::Missing) => return ctx.fail(WinError::CANNOT_FIND_WND_CLASS, 0),
        Err(reply) => return Ok(reply),
    };
    ctx.dll_mut().desktop.cascade = placement.cascade;
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("引いたクラスが無い"))?;
    let class_menu = if menu == 0 { class.menu_name.clone().map(|key| (class.instance, key)) } else { None };
    let entry_error = entry_error(ctx, api, atom)?;
    // メニューを渡さなければ、クラスのモジュールのクラスのメニューを読んで持つ (重なるウィンドウもポップアップも。
    // Windows 実機 guest/classmenu.golden)。
    // モジュールに無いクラスのメニューはメニューの無いウィンドウにする (Windows 実機 guest/classnomenu.golden)。その後の最後のエラーは、
    // スレッドの最初のウィンドウの WM_NCCREATE の後の 0 で測った。他のウィンドウのあるスレッドは測っていない。
    let menu = match class_menu {
        Some((module, name)) => match super::menu::resource::load_class_menu(ctx, api, module, &name)? {
            Some(handle) => handle,
            None if ctx.dll().windows.values().any(|window| window.thread == at.thread) => return Err(unsupported(api, User32Case::MissingClassMenuWithWindows)),
            None => 0,
        },
        None => menu,
    };
    let (hwnd, proc_addr, extra) = enlist(ctx.dll_mut(), atom)?;
    let rect = placement.rect;
    let window = Window {
        atom,
        thread: at.thread,
        proc_addr,
        style: placement.style,
        ex_style: placement.ex_style,
        instance,
        window: rect,
        seat: super::seat::Seat::default(),
        text: sake::text::Wide::default(),
        user_data: 0,
        extra: vec![0; sake::guest::host_len(extra)].into(),
        life: Life::Unborn,
        update: super::update::Update::default(),
        erase: false,
        unerased: false,
        size_pending: placement.overlapped,
        border: super::Border::Raw,
        icons: super::caption::Icons::default(),
        ime_status_open: false,
        deactivations: 0,
        left: crate::Moves::default(),
        shutdown_reason: false,
        cues_hidden: false,
        props: Vec::new(),
        menu: (menu != 0).then(|| super::menu::WindowMenu { handle: menu, items: Box::default() }),
        system_menu: None,
        scroll: None,
        family,
        children: Vec::new(),
        role: super::Role::Guest,
    };
    super::stacking::enter(ctx, hwnd, window);
    let args = created(args, rect, placement.ex_style);
    ctx.dll_mut().creating.insert(hwnd, args);
    if let Some(error) = entry_error {
        ctx.set_last_error(error)?;
    }
    if placement.min_max {
        let insets = super::frame::insets(api, super::frame::era(api, ctx.core())?, Styles { style: placement.style, ex_style: placement.ex_style }, false)?;
        let info = super::frame::min_max(ctx.dll().desktop.screen(), insets);
        return send(ctx, hwnd, WM_GETMINMAXINFO, Arg::Value(0), Arg::Block(info), UserThen::Create { hwnd, step: CreateStep::MinMax }.then());
    }
    send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), UserThen::Create { hwnd, step: CreateStep::NcCreate }.then())
}

/// CreateWindowExA が最初のメッセージの前に書く最後のエラー (Windows 実機 guest/createerr・iconerr・iconclass・iconfirst・
/// iconadjust・oncepopup・onceadjust・oncemetrics・ownedpop.golden)。クラスの小さいアイコンを作るときの最後のエラーにし
/// ([`super::class::icon::window_begins`])、続けてプロセスで最初の GetSystemMetrics の準備を共にし、まだなら 0 にする。
///
/// # 契約
/// - 拒む: [`super::class::icon::window_begins`] と [`super::frame::MetricsOnce::first`] の拒むものなら `End`
/// - 後: 書く最後のエラー (書かなければ `None`) @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests iconfirst::the_default_host_matches_windows) @test(sake::guests iconadjust::the_default_host_matches_windows) @test(sake::guests oncepopup::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスの小さいアイコンを作った後で準備が拒む
/// - 順序: クラスの小さいアイコンを作ってから準備を共にする
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u16) -> Result<Option<WinError>, End>)]
fn entry_error(ctx: &mut Ctx<'_, '_, User>, api: &'static str, atom: u16) -> Result<Option<WinError>, End> {
    let error = super::class::icon::window_begins(ctx.dll_mut(), api, atom)?;
    let first = ctx.dll_mut().local.metrics.first(api)?;
    Ok(if first { Some(WinError::SUCCESS) } else { error })
}

/// CreateWindowExA の続き: 戻ってきたメッセージ `step` の結果 `result` を受け、次を送る。
///
/// # 契約
/// - 拒む: 子でないウィンドウの WM_NCCREATE が 0 か WM_CREATE が -1 を返せば `End`。作成の途中のウィンドウか引数が無いか、MINMAXINFO が 40 バイトか WM_NCCALCSIZE の長方形が 16 バイトでなければ内部の不変条件の違反
/// - 後: (重なるウィンドウは WM_GETMINMAXINFO の答えの範囲に大きさを収めてから) WM_NCCREATE、WM_NCCALCSIZE、WM_CREATE、(ポップアップだけ) WM_SIZE と WM_MOVE を Windows と同じ順で一つずつ送り、WM_NCCALCSIZE の答えをクライアントの長方形にする。スレッドに他のウィンドウが無ければ WM_NCCREATE が戻った後で最後のエラーを 0 にする。最後のメッセージが戻ればウィンドウを生かし、作成の引数を忘れてハンドルを返す。子のウィンドウは WM_MOVE に親のクライアントの左上からの位置を入れ、その後を [`super::child::created`]、断られた後を [`super::child::refused`] が続ける @test(sake::guests childwin::the_default_host_matches_windows)
/// - 順序: (WM_GETMINMAXINFO →) WM_NCCREATE → WM_NCCALCSIZE → WM_CREATE (→ WM_SIZE → WM_MOVE)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, CreateStep, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn create_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: CreateStep, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let args = *ctx.dll().creating.get(&hwnd).ok_or(state("作成の途中のウィンドウの引数が無い"))?;
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作成の途中のウィンドウが無い"))?;
    let next = |step| UserThen::Create { hwnd, step }.then();
    match step {
        CreateStep::MinMax => {
            let rect = contents.first().and_then(|info| super::frame::track(window.window, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            window.window = rect;
            send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::NcCreate))
        }
        CreateStep::NcCreate => {
            if result == 0 {
                return super::child::refused(ctx, hwnd, CreateStep::NcCreate);
            }
            let rect = window.window.bytes().to_vec();
            window.life = Life::Creating;
            // スレッドの最初のウィンドウ (WM_NCCREATE の戻った他のウィンドウが無い) は、WM_NCCREATE の後、WM_NCCALCSIZE の前に最後の
            // エラーが 0 になる (Windows 実機 guest/createerr.golden: 題名の欄のあるウィンドウもポップアップも。二つ目は 0 にならない。
            // guest/childwinw.golden の early: 親の WM_NCCREATE の中で作る子も 0 になる)。
            let alone = !ctx.dll().windows.iter().any(|(other, entry)| *other != hwnd && entry.thread == thread && entry.life != Life::Unborn);
            if alone {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            send(ctx, hwnd, WM_NCCALCSIZE, Arg::Value(0), Arg::Block(rect), next(CreateStep::NcCalcSize))
        }
        CreateStep::NcCalcSize => {
            let bytes: [u8; 16] = contents.first().and_then(|bytes| bytes.as_slice().try_into().ok()).ok_or(state("WM_NCCALCSIZE の長方形"))?;
            let (outer, client) = (window.window, Rect::from_bytes(bytes));
            let (user, surfaces, _) = super::needs::surfaces(ctx);
            user.settle(surfaces, hwnd, outer, client).ok_or(state("作るウィンドウが無い"))?;
            send(ctx, hwnd, WM_CREATE, Arg::Value(0), Arg::Block(create_struct(&args)), next(CreateStep::Create))
        }
        CreateStep::Create => {
            if result == u32::MAX {
                return super::child::refused(ctx, hwnd, CreateStep::Create);
            }
            if window.size_pending {
                return created_window(ctx, thread, hwnd);
            }
            let (width, height) = window.client().size();
            let size = (height & 0xFFFF) << 16 | (width & 0xFFFF);
            send(ctx, hwnd, WM_SIZE, Arg::Value(SIZE_RESTORED), Arg::Value(size), next(CreateStep::Size))
        }
        CreateStep::Size => {
            let (family, client) = (window.family, window.client());
            let origin = super::input::point_lparam(super::family::relative(ctx.dll(), family, client).ok_or(state("子の親が無い"))?);
            send(ctx, hwnd, WM_MOVE, Arg::Value(0), Arg::Value(origin), next(CreateStep::Move))
        }
        CreateStep::Move => match window.family {
            super::Family::Child { parent, id } => super::child::created(ctx, thread, hwnd, parent, id),
            super::Family::Top | super::Family::Owned { .. } => created_window(ctx, thread, hwnd),
        },
    }
}

/// 作成を終える: ウィンドウを生かし、作成の引数を忘れてハンドルを返す。題名の欄のある親の無いウィンドウには、DWM の
/// WM_DWMNCRENDERINGCHANGED (1) を作ったスレッドへ投函する (Windows 実機 guest/movewin.golden: 隠れたままでも作った直後に
/// 取り出せる)。
///
/// # 契約
/// - 拒む: 持ち主の無いウィンドウを WS_VISIBLE で作るのに [`super::shown::shown_behind`] の偽の組のとき、持ち主のあるものを [`super::form::popup_steps`] の拒む様子で作るとき、投函の kome の失敗か、最後のエラーを書けないなら `End`
/// - 後: ウィンドウがあれば生かし、作成の引数を忘れ、プロセスで最初の子のあるウィンドウなら最後のエラーを 0 にし、題名の欄のある親の無いウィンドウなら WM_DWMNCRENDERINGCHANGED を投函して、ハンドルを返す答え。WS_VISIBLE で作るなら、見せる列 (持ち主が無ければ [`super::input::api::empty_popup_steps`]、あれば [`super::form::popup_steps`]) を始めて、終えたらハンドルを返す @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests showpopup::the_default_host_matches_windows) @test(the_frame_scenario_translated_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
pub(super) fn created_window(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let api = ctx.dll().encoding(hwnd).ok_or(state("作ったウィンドウの文字種が無い"))?.create_window();
    // WS_VISIBLE で作るウィンドウは、作る列の後で ShowWindow(SW_SHOW) と同じ列を送る (guest/createvis.golden)。
    let visible = ctx.dll().creating.get(&hwnd).is_some_and(|args| args.get(3).is_some_and(|style| style & super::frame::WS_VISIBLE != 0));
    let owner = ctx.dll().windows.get(&hwnd).and_then(|window| super::family::owner(window.family));
    if visible && owner.is_none() && !super::shown::visible_shown(ctx) {
        return Err(unsupported(api, User32Case::VisibleUnderOtherForeground));
    }
    let mut rendered = false;
    if let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
        window.life = Life::Alive;
        rendered = super::frame::captioned(window.style) && super::family::listed(window.family);
    }
    ctx.dll_mut().creating.remove(&hwnd);
    // プロセスで最初に、作成の中で子を持ったウィンドウの作成の終わりに、最後のエラーが 0 になる (Windows 実機 guest/createend.golden の
    // alone.child。二つ目からは変えない)。
    if ctx.dll().windows.get(&hwnd).is_some_and(|window| !window.children.is_empty()) && !core::mem::replace(&mut ctx.dll_mut().local.parent_created, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if rendered {
        post_rendering(ctx, thread, hwnd, true)?;
    }
    if visible {
        let steps = match owner {
            Some(owner) => super::form::popup_steps(ctx.dll(), hwnd, owner).map_err(|case| unsupported(api, case))?,
            None => super::input::api::empty_popup_steps(hwnd),
        };
        return super::seq::run(ctx, thread, steps, super::seq::Done::Value(hwnd.0));
    }
    Ok(Reply::Return(hwnd.0))
}

/// DWM がウィンドウ `hwnd` の枠を描くか (`drawn`) の変わった知らせ WM_DWMNCRENDERINGCHANGED をスレッド `thread` へ投函する。
///
/// # 契約
/// - 拒む: 投函の kome の失敗なら `End`
/// - 後: wParam が描けば 1、描かなければ 0 のメッセージを一つ投函する @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
pub(super) fn post_rendering(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, drawn: bool) -> Result<(), End> {
    let time = super::TickCount::at(ctx.now());
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    super::msg::post(user, env, thread, super::Message { hwnd: hwnd.0, message: super::defproc::WM_DWMNCRENDERINGCHANGED, wparam: u32::from(drawn), lparam: 0, time, pt })
}
