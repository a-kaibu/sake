//! 自前の AppKit の頁: AppKit のクラスのメソッドの機械語と、そのデータ (クラス、一つだけのアプリと知らせのオブジェクト、
//! 送るセレクタの名前)。
//!
//! メソッドの機械語はホストを呼ぶだけで、状態はホストが持つ。メッセージを送るメソッド (`run`・`terminate:`・
//! `performClick:`) は、ホストに次に送るものを聞いて `objc_msgSend` で送る。ホストは受け手を RDI、セレクタを RSI、引数を RDX に
//! 置いて RAX に 1 を返し、送るものが無ければ RAX に 0 を返す。

use sake_num::len64;

mod alert;
mod assembly;
mod buttons;
mod class;
mod combo;
mod constants;
mod containers;
mod decor;
mod events;
mod files;
mod imports;
mod nib;
mod panels;
mod fields;
mod method;
mod menus;
mod window;
mod methods;
mod notifications;
mod page;
mod ranges;
mod screen;
mod sending;
mod styles;
mod tabs;
mod text;
mod timers;

pub use class::Class;
pub use combo::ComboMethod;
pub use decor::{DecorMethod, Named};
pub use events::{DateMethod, EventMethod};
pub use panels::PanelMethod;
pub use screen::{COREGRAPHICS, ScreenMethod};
pub use files::FileMethod;
pub use imports::{Bundle, Constant, Exit, Imports, Send};
pub use nib::NibMethod;
pub use menus::MenuMethod;
use constants::Placed;
pub use notifications::{CenterMethod, NoteMethod};
use assembly::{Assembly, Main};
pub use method::Method;
pub use tabs::TabMethod;
pub use text::TextMethod;
pub use sending::Sending;
pub use methods::{AlertMethod, Application, Array, ButtonSetting, ColorMethod, Factory, FieldSetting, Flag, FontMethod, Manager, Range, Setting, TimerMethod, View, Window};

use crate::appkit::Notice;
use crate::libsystem::PAGE;
use crate::objc::{Definition, Extension};
use crate::objc::library::{Call, Code, named};

/// AppKit のインストール名。
pub const APPKIT: &[u8] = b"/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit";

/// AppKit の頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppKit {
    /// コードの頁のバイト列。
    pub code: Vec<u8>,
    /// データの頁のバイト列。
    pub data: Vec<u8>,
    /// 取り込める名前と、番地。
    pub symbols: Vec<(&'static [u8], u64)>,
    /// 登録するクラス。
    pub classes: Vec<Definition>,
    /// ほかのライブラリのクラスに足すメソッド。
    pub extensions: Vec<Extension>,
    /// `objc_msgSend` の番地。
    pub send: u64,
    /// 一つだけのアプリのオブジェクト。
    pub shared: u64,
    /// 一つだけの `NSFontManager`。
    pub manager: u64,
    /// 主の実行ループのオブジェクト。
    pub run_loop: u64,
    /// 実行ループのモードの定数の文字列 (既定と共通)。
    pub modes: [u64; 2],
    /// 送るセレクタと、その番地。
    pub selectors: [(Notice, &'static [u8], u64); 5],
    /// `windowShouldClose:` のセレクタの番地。
    pub should_close: u64,
    /// `changeColor:` のセレクタの番地。
    pub change_color: u64,
    /// `changeFont:` のセレクタの番地。
    pub change_font: u64,
}

impl AppKit {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この頁にある名前なら番地 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }

    /// `class` のクラスとメタクラスの番地。
    ///
    /// # 契約
    /// - 後: 登録するクラスの番地 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn class(&self, class: Class) -> Option<[u64; 2]> {
        self.classes.iter().find(|definition| definition.name == class.name()).map(|definition| [definition.at, definition.meta])
    }
}

/// クラスのメソッド。
type Methods = Vec<(Vec<u8>, u64)>;

fn methods<const N: usize>(list: [(&[u8], u64); N]) -> Methods {
    list.into_iter().map(|(name, at)| (name.to_vec(), at)).collect()
}

/// `base` に置く AppKit。
///
/// # 契約
/// - 後: 取り込める名前と、`NSObject` の下のクラス @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
#[must_use]
pub fn appkit(base: u64, imports: Imports) -> AppKit {
    let mut assembly = Assembly { code: Code { bytes: Vec::new(), base }, send: imports.send };
    let place = |offset: usize| base.wrapping_add(len64(PAGE)).wrapping_add(len64(offset));
    // アプリのオブジェクトを聞き、`NSApp` にも置いて返す。
    let shared = assembly.code.begin();
    assembly.code.host(Call::App(Method::Application(Application::Shared)));
    // mov r11, imm64 ; mov [r11], rax ; ret
    assembly.code.put(&[0x49, 0xBB]);
    assembly.code.put(&place(page::APP).to_le_bytes());
    assembly.code.put(&[0x49, 0x89, 0x03, 0xC3]);
    let policy = assembly.ask(Method::Application(Application::SetActivationPolicy));
    let delegate = assembly.ask(Method::Application(Application::SetDelegate));
    let run = assembly.drive(Sending::Run, |_| {});
    let terminate = assembly.drive(Sending::Terminate, |code| {
        // xor edi, edi
        code.put(&[0x31, 0xFF]);
        code.call(imports.exit.0);
    });
    let finish = assembly.drive(Sending::FinishLaunching, |_| {});
    let application = methods([(b"setActivationPolicy:", policy), (b"setDelegate:", delegate), (b"run", run), (b"terminate:", terminate), (b"finishLaunching", finish)]);
    let stopping = methods([(b"stop:", assembly.ask(Method::Application(Application::Stop))), (b"isRunning", assembly.ask(Method::Application(Application::IsRunning))), (b"delegate", assembly.ask(Method::Application(Application::Delegate)))]);
    let panels = panels::tables(&mut assembly);
    let window: Methods = window::table(&mut assembly).into_iter().chain(panels.window.iter().cloned()).collect();
    let mut view = methods([
        (b"initWithFrame:", assembly.ask(Method::View(View::Init))),
        (b"addSubview:", assembly.ask(Method::View(View::AddSubview))),
        (b"subviews", assembly.ask(Method::View(View::Subviews))),
        (b"isFlipped", assembly.ask(Method::View(View::Is(Flag::Flipped)))),
        (b"setAutoresizingMask:", assembly.ask(Method::View(View::Set(Setting::Resizing)))),
        (b"setBounds:", assembly.ask(Method::View(View::SetBounds))),
    ]);
    let alert = alert::table(&mut assembly);
    let filing = files::tables(&mut assembly);
    let [titled, scroll] = containers::tables(&mut assembly);
    let [mut tabbed, heading] = tabs::tables(&mut assembly);
    let [count, object_at] = [Array::Count, Array::ObjectAt].map(|method| assembly.ask(Method::Array(method)));
    let mut array = methods([(b"count", count), (b"objectAtIndex:", object_at), (b"objectAtIndexedSubscript:", object_at), (b"enumerateObjectsUsingBlock:", screen::enumerate(&mut assembly, count, object_at))]);
    let [display, display_class] = screen::tables(&mut assembly);
    let [control, field] = fields::tables(&mut assembly);
    let [text, text_view] = text::tables(&mut assembly);
    let combo = combo::table(&mut assembly);
    let [button, switch, label, pushed] = buttons::tables(&mut assembly);

    let [slider, level, indicator] = ranges::tables(&mut assembly);
    let [timer, timer_class, run_loop, run_loop_class] = timers::tables(&mut assembly);
    let [font, font_class, manager, manager_class, mut color, mut color_class] = styles::tables(&mut assembly);
    let manager: Methods = manager.into_iter().chain(panels.manager.iter().cloned()).collect();
    let looks = decor::tables(&mut assembly);
    let events = events::tables(&mut assembly);
    let [note, center, center_class] = notifications::tables(&mut assembly);
    let menus = menus::tables(&mut assembly);
    let application: Methods = application.into_iter().chain(stopping).chain(menus.application.iter().cloned()).chain(events.application.iter().cloned()).collect();
    view.extend(looks.view.iter().cloned());
    array.extend(filing.array.iter().cloned());
    tabbed.extend(looks.tabbed.iter().cloned());
    color.extend(looks.color.iter().cloned());
    color_class.extend(looks.color_class.iter().cloned());

    let at = |class: Class| {
        let before = Class::ALL.iter().take_while(|known| **known != class).count();
        let here = before.saturating_mul(2 * page::STRUCT);
        [place(here), place(here.saturating_add(page::STRUCT))]
    };
    let mut data = Vec::new();
    let mut classes = Vec::new();
    let mut symbols = Vec::new();
    let [_, root_meta] = at(Class::Responder);
    for class in Class::ALL {
        let [here, meta] = at(class);
        // クラス: isa はメタクラス。メタクラス: isa は根のメタクラス。上のクラスは表 (`classes`) で決めるので、ここでは 0
        for isa in [meta, root_meta] {
            for word in [isa, 0, place(page::CACHE), 0, 0] {
                data.extend_from_slice(&word.to_le_bytes());
            }
        }
        let (instance, meta_methods): (&Methods, &[&Methods]) = match class {
            Class::ImageView => (&looks.picture, &[]),
            Class::Image => (const { &Vec::new() }, &[&looks.image_class]),
            Class::Layer => (&looks.layer, &[]),
            Class::Menu => (&menus.menu, &[]),
            Class::MenuItem => (&menus.item, &[&menus.item_class]),
            Class::Application => (&application, &[]),
            Class::Window => (&window, &[]),
            Class::View => (&view, &[]),
            Class::Array => (&array, &[&filing.array_class]),
            Class::Screen => (&display, &[&display_class]),
            Class::SavePanel => (&filing.save, &[&filing.save_class]),
            Class::OpenPanel => (&filing.open, &[&filing.open_class]),
            Class::Url => (&filing.url, &[&filing.url_class]),
            Class::Alert => (&alert, &[]),
            Class::Box => (&titled, &[]),
            Class::ScrollView => (&scroll, &[]),
            Class::TabView => (&tabbed, &[]),
            Class::TabViewItem => (&heading, &[]),
            Class::Control => (&control, &[]),
            Class::TextField => (&field, &[&label]),
            Class::Text => (&text, &[]),
            Class::TextView => (&text_view, &[]),
            Class::ComboBox => (&combo, &[]),
            Class::Button => (&button, &[&pushed]),
            Class::Font => (&font, &[&font_class]),
            Class::FontManager => (&manager, &[&manager_class]),
            Class::Color => (&color, &[&color_class]),
            Class::Switch => (&switch, &[]),
            Class::Slider => (&slider, &[]),
            Class::ProgressIndicator => (&indicator, &[]),
            Class::LevelIndicator => (&level, &[]),
            Class::Timer => (&timer, &[&timer_class]),
            Class::RunLoop => (&run_loop, &[&run_loop_class]),
            Class::Notification => (&note, &[]),
            Class::Event => (&events.event, &[]),
            Class::Date => (const { &Vec::new() }, &[&events.date_class]),
            Class::ColorPanel => (&panels.panel, &[&panels.panel_class]),
            Class::NotificationCenter => (&center, &[&center_class]),
            Class::Responder | Class::FontPanel => (const { &Vec::new() }, &[]),
        };
        let mut class_methods: Methods = meta_methods.iter().flat_map(|list| list.iter().cloned()).collect();
        if class == Class::Application {
            class_methods.push((b"sharedApplication".to_vec(), shared));
        }
        let superclass = match class.superclass() {
            Some(superclass) => {
                let [superclass, _] = at(superclass);
                superclass
            }
            None => imports.object.0,
        };
        classes.push(Definition { at: here, meta, superclass: Some(superclass), name: class.name().to_vec(), instance_start: 8, instance_size: 8, methods: instance.clone(), class_methods, ivars: Vec::new() });
        if let Some([name, meta_name]) = class.symbols() {
            symbols.push((name, here));
            symbols.push((meta_name, meta));
        }
    }
    let filled = page::fill(&mut data, Placed { base: place(0), strings: imports.constant.0 }, |class| at(class)[0]);
    symbols.extend(filled.symbols);
    symbols.push((b"_NSRectFill", assembly.drawing()));
    symbols.extend(screen::functions(&mut assembly));
    symbols.push((b"_NSApplicationMain", assembly.main(Main { application: at(Class::Application)[0], shared, first: Method::Nib(NibMethod::Main), then: Sending::Nib, run, exit: imports.exit.0 })));
    symbols.push((b"_NSSearchPathForDirectoriesInDomains", filing.search));
    let extensions = vec![nib::extension(&mut assembly, imports.bundle)];
    AppKit {
        send: imports.send.0,
        code: assembly.code.bytes,
        data,
        symbols,
        classes,
        extensions,
        shared: place(page::SHARED),
        manager: place(page::MANAGER),
        run_loop: place(page::LOOP),
        modes: filled.modes,
        selectors: filled.selectors,
        should_close: filled.should_close,
        change_color: filled.change_color,
        change_font: filled.change_font,
    }
}

#[cfg(test)]
mod tests;
