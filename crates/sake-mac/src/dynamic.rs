//! 動的リンクのコマンドの始め方: 自前の libSystem を置き、番地を書き、`main` を呼ぶ形を作る。
//!
//! 本物の dyld と libSystem は使わない。扱わないものに当たれば、始める前に対応範囲の外で止まる。

use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_mac_core::bind::{self, Unbound, Write};
use sake_mac_core::libsystem::{self, Library};
use sake_mac_core::appkit::library::{self as appkit, APPKIT, AppKit};
use sake_mac_core::foundation::library::{self as foundation, COREFOUNDATION, FOUNDATION, Framework, Functions, Pools, Releasing, Root};
use sake_mac_core::objc::image::Loading;
use sake_mac_core::objc::library::startup_table;
use sake_mac_core::objc::{self, Definition, Runtime, Slide};
use sake_macho::{Image, Linking, Registers, Template};
use sake_mem::guest::len64;
use sake_geom::Span;
use sake_num::{Absent, OrAbsent as _};

use crate::calls::Signals;
use crate::calls::Messaging;
use crate::end::{self, End, Linkage, Name, Signal, Unsupported};
use crate::mman::ProcessMemory;
use crate::stack::Contents;

/// 自前の libSystem を置く番地 (macOS の共有のライブラリのある辺り)。
pub(crate) const LIBRARY: u64 = 0x7FF8_0000_0000;
/// 自前の libobjc を置く番地。
pub(crate) const OBJC: u64 = 0x7FF9_0000_0000;
/// 自前の Foundation を置く番地。
pub(crate) const FRAMEWORKS: u64 = 0x7FFA_0000_0000;
/// 自前の AppKit を置く番地。
pub(crate) const APPLICATION_KIT: u64 = 0x7FFB_0000_0000;
/// 読むだけの権限 (`PROT_READ`)。
const READ: u32 = 1;

/// 読み込みの前に決めたもの。
pub(crate) struct Linked {
    writes: Vec<Write>,
    library: Library,
    objc: Option<Prepared>,
    /// ハンドラが戻る、libSystem の番地。
    trampoline: u64,
    /// libSystem の `abort`。
    abort: u64,
    /// libdispatch がプロセスを止めるときの命令。
    crash: u64,
    /// ずらした後の、スレッドごとの変数の始まりの値。
    thread_local: Option<Template>,
}

/// libobjc を読み込む実行ファイルの、ランタイム。
struct Prepared {
    library: objc::library::Library,
    /// 読み込む実行ファイルの Foundation。
    foundation: Option<Framework>,
    /// 読み込む実行ファイルの AppKit。
    appkit: Option<AppKit>,
    runtime: Runtime,
    /// 決め直したインスタンス変数の位置。
    slides: Vec<Slide>,
    /// 実行ファイルのセレクタの名前と、番地を持つ欄。
    selectors: Vec<(Vec<u8>, u64)>,
    /// `+load` があるときの、呼び出しの表の番地。
    startup: Option<u64>,
}

impl Linked {
    /// `stdout` と `stderr` の `FILE *` の値と、その記述子。
    pub(crate) const fn streams(&self) -> [(u64, u8); 2] {
        self.library.streams
    }

    /// libSystem の名前と番地。
    pub(crate) fn exports(&self) -> Vec<(&'static [u8], u64)> {
        self.library.symbols.iter().map(|&(name, at)| (name, LIBRARY.saturating_add(len64(at)))).collect()
    }

    /// スレッドごとの変数の始まりの値。
    pub(crate) const fn thread_local(&self) -> Option<Template> {
        self.thread_local
    }

    /// シグナルの状態の始まり (libSystem の戻り先・`abort`・停止の命令を持つ)。
    pub(crate) fn signals(&self) -> Signals {
        Signals { trampoline: self.trampoline, abort: self.abort, crash: self.crash, ..Signals::default() }
    }

    /// 標準入力の `FILE *` の値。
    pub(crate) const fn input(&self) -> u64 {
        self.library.input
    }

    /// Objective-C のランタイムの状態。libobjc を読み込まなければ `None`。
    pub(crate) fn messaging(&mut self) -> Option<Messaging> {
        let prepared = self.objc.as_mut()?;
        let selectors = core::mem::take(&mut prepared.selectors);
        let runtime = core::mem::replace(&mut prepared.runtime, Runtime::empty());
        Some(Messaging::new(runtime, selectors, &prepared.library, prepared.foundation.as_ref(), prepared.appkit.as_ref()))
    }
}

const fn outside(linkage: Linkage) -> End {
    End::Unsupported(Unsupported::Linking(linkage))
}

/// `exe` の動的リンクの内容を決める。
///
/// # 契約
/// - 拒む: `LC_MAIN` でない実行ファイル、決めたスタックの大きさ、読めない表、無いライブラリや名前は対応範囲の外 @test(a_missing_name_is_reported)
/// - 後: 書く番地と、置く libSystem @test(a_dynamic_command_calls_libsystem)
pub(crate) fn link(exe: &[u8], image: &Image<'_>) -> Result<Linked, End> {
    // (`LC_UNIXTHREAD` の実行ファイルは `main` を持たず、自分の `start` から始まる)
    if image.main.is_some_and(|main| main.stack_size != 0) {
        return Err(outside(Linkage::StackSize));
    }
    let linking = sake_macho::linking(exe).map_err(|refused| outside(Linkage::Table(refused)))?;
    let library = libsystem::library(LIBRARY);
    let runtime = linking.libraries.iter().any(|library| library.name == bind::LIBOBJC).then(|| objc::library::library(OBJC));
    // (AppKit は Foundation の文字列を返すので、Foundation も置く)
    let frameworks = linking.libraries.iter().any(|library| [FOUNDATION, COREFOUNDATION, APPKIT].contains(&library.name));
    // (Foundation のクラスは `NSObject` の下なので、libobjc も読み込む実行ファイルだけに置く)
    let foundation = runtime.as_ref().filter(|_| frameworks).and_then(|runtime| {
        let pools = Pools { push: runtime.find(b"_objc_autoreleasePoolPush")?, pop: runtime.find(b"_objc_autoreleasePoolPop")? };
        let dealloc = runtime.methods.iter().find(|(name, _)| *name == sake_mac_core::objc::library::Named::Dealloc.name()).map(|(_, at)| *at)?;
        let releasing = Releasing { release: runtime.find(b"_objc_release")?, dealloc };
        Some(foundation::framework(FRAMEWORKS, Root(runtime.object), Functions { pools, releasing }))
    });
    let asks = linking.libraries.iter().any(|library| library.name == APPKIT);
    let exit = library.find(b"_exit").map(|at| appkit::Exit(LIBRARY.saturating_add(len64(at))));
    let constant = foundation.as_ref().and_then(|foundation| foundation.find(b"___CFConstantStringClassReference")).map(appkit::Constant);
    let application = runtime.as_ref().filter(|_| asks).and_then(|runtime| {
        let imports = appkit::Imports { object: Root(runtime.object), send: appkit::Send(runtime.find(b"_objc_msgSend")?), exit: exit?, constant: constant?, bundle: appkit::Bundle(foundation.as_ref()?.find(b"_OBJC_CLASS_$_NSBundle")?) };
        Some(appkit::appkit(APPLICATION_KIT, imports))
    });
    let symbol = |from: &[u8], name: &[u8]| {
        if from == bind::LIBOBJC {
            runtime.as_ref()?.find(name)
        } else if from == bind::LIBSYSTEM {
            // (`_Block_object_assign` などは libclosure の名前で、本体は libobjc の頁にある)
            library.find(name).map(|at| LIBRARY.saturating_add(len64(at))).or_else(|| runtime.as_ref()?.find(name))
        } else if from == APPKIT || from == appkit::COREGRAPHICS {
            application.as_ref()?.find(name)
        } else {
            // (`NSTimer` と実行ループは Foundation の名前で、本体は AppKit の頁にある)
            let framework = || foundation.as_ref()?.find(name).or_else(|| application.as_ref()?.find(name));
            framework().or_else(|| library.framework(from, name).map(|at| LIBRARY.saturating_add(len64(at))))
        }
    };
    let writes = bind::writes(&linking, image.slide, symbol).map_err(|unbound| {
        outside(match unbound {
            Unbound::Library(name) => Linkage::Library(Name::new(name)),
            Unbound::Symbol(name) => Linkage::Symbol(Name::new(name)),
            Unbound::Source(name) => Linkage::Source(Name::new(name)),
        })
    })?;
    let objc = match runtime {
        None => None,
        Some(runtime) => Some(prepare(exe, image, &linking, runtime, Frameworks { foundation, appkit: application })?),
    };
    let thread_local = linking.thread_local.map(|template| Template { start: template.start.wrapping_add(image.slide), ..template });
    let trampoline = LIBRARY.saturating_add(len64(library.find(libsystem::TRAMPOLINE).ok_or_else(|| crate::end::state("libSystem に戻り先が無い"))?));
    let abort = LIBRARY.saturating_add(len64(library.find(b"_abort").ok_or_else(|| crate::end::state("libSystem に abort が無い"))?));
    let crash = LIBRARY.saturating_add(len64(library.find(libsystem::CRASH).ok_or_else(|| crate::end::state("libSystem に停止の命令が無い"))?));
    Ok(Linked { writes, library, objc, trampoline, abort, crash, thread_local })
}

/// 入口の呼び方と、その RSP。
#[derive(Clone, Copy)]
enum Enter {
    /// `main(argc, argv, envp, apple)` を呼ぶ。
    Main(u64),
    /// 実行ファイルの `start` へ移る。引数の数が RSP の先頭。
    Start(u64),
}

impl Enter {
    const fn pointer(self) -> u64 {
        match self {
            Self::Main(at) | Self::Start(at) => at,
        }
    }
}

const fn unhandled(messaging: end::Messaging) -> End {
    End::Unsupported(Unsupported::Messaging(messaging))
}

/// 読み込む実行ファイルの自前のフレームワーク。
struct Frameworks {
    foundation: Option<Framework>,
    appkit: Option<AppKit>,
}

/// `+load` の呼び出しがあれば、libobjc のデータの頁に表を足して、その番地を返す。
fn startup(library: &mut objc::library::Library, calls: &[Loading], entry: u64) -> Result<Option<u64>, End> {
    if calls.is_empty() {
        return Ok(None);
    }
    library.data.resize(library.data.len().next_multiple_of(8), 0);
    let at = OBJC.saturating_add(len64(libsystem::PAGE.saturating_add(library.data.len())));
    library.data.extend_from_slice(&startup_table(at, calls, entry));
    // (表が一枚の頁に収まらない数の `+load` は扱わない)
    if library.data.len() > libsystem::PAGE {
        return Err(unhandled(end::Messaging::Load));
    }
    Ok(Some(at))
}

/// 実行ファイルのクラスを、`NSObject` と一緒に登録する。
fn prepare(exe: &[u8], image: &Image<'_>, linking: &Linking<'_>, mut library: objc::library::Library, frameworks: Frameworks) -> Result<Prepared, End> {
    let slide = image.slide;
    let Frameworks { foundation, appkit } = frameworks;
    let table = sake_macho::objc(exe).map_err(|refused| unhandled(end::Messaging::Table(refused)))?;
    // (libobjc を読み込む実行ファイルの取り込みは、上の書き換えで全て解けている)
    let import = |number: usize| {
        let name = linking.imports.get(number)?.name;
        library.find(name).or_else(|| foundation.as_ref()?.find(name)).or_else(|| appkit.as_ref()?.find(name))
    };
    let (classes, mut extensions) = objc::image::definitions(&table, slide, import).map_err(|number| outside(Linkage::Symbol(Name::new(linking.imports.get(number).map(|import| import.name).absent_default(Absent::PastEnd)))))?;
    let owned = |methods: &[(&[u8], u64)]| methods.iter().map(|(name, at)| (name.to_vec(), *at)).collect();
    let object = Definition { at: library.object, meta: library.meta, name: b"NSObject".to_vec(), instance_size: 8, methods: owned(&library.methods), class_methods: owned(&library.class_methods), ..Definition::default() };
    let mut definitions = vec![object];
    if let Some(page) = &foundation {
        definitions.extend_from_slice(&page.classes);
        definitions.extend_from_slice(&page.bare);
    }
    if let Some(page) = &appkit {
        definitions.extend_from_slice(&page.classes);
        extensions.extend_from_slice(&page.extensions);
    }
    definitions.extend(classes);
    let (runtime, slides) = Runtime::new(&definitions, &extensions).map_err(|refused| unhandled(end::Messaging::Classes(refused)))?;
    let selectors = table.selectors.iter().map(|selector| (selector.name.to_vec(), selector.at.wrapping_add(slide))).collect();
    let calls = objc::image::load_methods(&table, slide, import).map_err(|number| outside(Linkage::Symbol(Name::new(linking.imports.get(number).map(|import| import.name).absent_default(Absent::PastEnd)))))?;
    let startup = startup(&mut library, &calls, image.entry)?;
    Ok(Prepared { library, foundation, appkit, runtime, slides, selectors, startup })
}

impl Linked {
    /// 実行ファイルを置いたメモリに libSystem を置き、番地を書き、`main` を呼ぶ直前のレジスタと RSP を返す。`arguments` は
    /// 始めのスタックの、引数の数の番地。
    ///
    /// # 契約
    /// - 拒む: 書けない番地と重なる置き場所は対応範囲の外、書いた後で戻り先を置けなければ SIGKILL
    /// - 後: `main(argc, argv, envp, apple)` を、戻り値で終わる戻り先を積んで呼ぶ形。`__DATA_CONST` は読むだけ @test(a_dynamic_command_calls_libsystem)
    /// - 失敗: 変えうる memory, files — 始める前なので、実行は終わる
    pub(crate) fn apply<R: Region, S: Store>(&self, memory: &mut ProcessMemory<'_, R>, files: &mut Files<S>, image: &Image<'_>, contents: &Contents<'_>, arguments: u64) -> Result<(Registers, u64, u64), End> {
        memory.library(LIBRARY, &self.library.code)?;
        if memory.copy_out(files, LIBRARY.saturating_add(len64(libsystem::PAGE)), &self.library.data)? < self.library.data.len() {
            return Err(outside(Linkage::Unwritable));
        }
        for write in &self.writes {
            let bytes = write.value.to_le_bytes();
            if memory.copy_out(files, write.at, &bytes)? < bytes.len() {
                return Err(outside(Linkage::Unwritable));
            }
        }
        if let Some(prepared) = &self.objc {
            memory.library(OBJC, &prepared.library.code)?;
            if memory.copy_out(files, OBJC.saturating_add(len64(libsystem::PAGE)), &prepared.library.data)? < prepared.library.data.len() {
                return Err(outside(Linkage::Unwritable));
            }
            if let Some(foundation) = &prepared.foundation {
                memory.library(FRAMEWORKS, &foundation.code)?;
                if memory.copy_out(files, FRAMEWORKS.saturating_add(len64(libsystem::PAGE)), &foundation.data)? < foundation.data.len() {
                    return Err(outside(Linkage::Unwritable));
                }
            }
            if let Some(page) = &prepared.appkit {
                memory.library(APPLICATION_KIT, &page.code)?;
                if memory.copy_out(files, APPLICATION_KIT.saturating_add(len64(libsystem::PAGE)), &page.data)? < page.data.len() {
                    return Err(outside(Linkage::Unwritable));
                }
            }
            for slide in &prepared.slides {
                if memory.copy_out(files, slide.slot, &slide.offset.to_le_bytes())? < 4 {
                    return Err(outside(Linkage::Unwritable));
                }
            }
        }
        if let Some((start, end)) = image.sealed {
            memory.protect(Span { start, len: end.saturating_sub(start) }, READ).map_err(|_| outside(Linkage::Unwritable))?;
        }
        let enter = self.enter(memory, files, image, arguments)?;
        let past = |at: u64, list: &[&[u8]]| at.saturating_add(len64(list.len()).saturating_add(1).saturating_mul(8));
        let argv = arguments.saturating_add(8);
        let envp = past(argv, contents.arguments);
        let apple = past(envp, contents.environment);
        // (`getenv` は libSystem のデータの頁の番地から環境を読む)
        let slot = |offset: usize| LIBRARY.saturating_add(len64(libsystem::PAGE.saturating_add(offset)));
        let count = len64(contents.arguments.len());
        for (offset, value) in [(libsystem::ENVIRONMENT, envp), (libsystem::ARGUMENTS, argv), (libsystem::COUNT, count)] {
            if memory.copy_out(files, slot(offset), &value.to_le_bytes())? < 8 {
                return Err(outside(Linkage::Unwritable));
            }
        }
        let mut general = [0; 16];
        let [_, _, rcx, rdx, rdi, rsi, _, rsp, ..] = &mut general;
        *rsp = enter.pointer();
        if matches!(enter, Enter::Main(_)) {
            (*rdi, *rsi, *rdx, *rcx) = (len64(contents.arguments.len()), argv, envp, apple);
        }
        let startup = self.objc.as_ref().and_then(|prepared| Some((prepared.startup?, prepared.library.loader)));
        let entry = match startup {
            Some((table, loader)) => {
                let [_, rbx, ..] = &mut general;
                *rbx = table;
                loader
            }
            None => image.entry,
        };
        Ok((Registers { general, flags: 0 }, enter.pointer(), entry))
    }

    /// 入口に渡すスタックを整える。`LC_MAIN` なら戻り先を積み、`LC_UNIXTHREAD` ならカーネルの置いた形のまま。
    fn enter<R: Region, S: Store>(&self, memory: &mut ProcessMemory<'_, R>, files: &mut Files<S>, image: &Image<'_>, arguments: u64) -> Result<Enter, End> {
        if image.main.is_none() {
            return Ok(Enter::Start(arguments));
        }
        // 呼ぶ直前の RSP は 16 の倍数で、入口では戻り先の分だけ下
        let pointer = (arguments & !15).saturating_sub(8);
        let back = LIBRARY.saturating_add(len64(self.library.main_return));
        if memory.copy_out(files, pointer, &back.to_le_bytes())? < 8 {
            return Err(End::Signaled(Signal::Kill));
        }
        Ok(Enter::Main(pointer))
    }
}
