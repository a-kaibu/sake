//! 動的リンクのコマンドの始め方: 自前の libSystem を置き、番地を書き、`main` を呼ぶ形を作る。
//!
//! 本物の dyld と libSystem は使わない。扱わないものに当たれば、始める前に対応範囲の外で止まる。

use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_mac_core::bind::{self, Unbound, Write};
use sake_mac_core::libsystem::{self, Library};
use sake_macho::{Image, Registers};
use sake_mem::guest::len64;

use crate::end::{End, Linkage, Name, Signal, Unsupported};
use crate::mman::ProcessMemory;
use crate::stack::Contents;

/// 自前の libSystem を置く番地 (macOS の共有のライブラリのある辺り)。
pub(crate) const LIBRARY: u64 = 0x7FF8_0000_0000;
/// 読むだけの権限 (`PROT_READ`)。
const READ: u32 = 1;

/// 読み込みの前に決めたもの。
pub(crate) struct Linked {
    writes: Vec<Write>,
    library: Library,
}

impl Linked {
    /// `stdout` と `stderr` の `FILE *` の値と、その記述子。
    pub(crate) const fn streams(&self) -> [(u64, u8); 2] {
        self.library.streams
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
///
/// 篩型で絞らない: どのファイルでも (扱えなければ拒む)
pub(crate) fn link(exe: &[u8], image: &Image<'_>) -> Result<Linked, End> {
    let main = image.main.ok_or(End::Unsupported(Unsupported::Linker))?;
    if main.stack_size != 0 {
        return Err(outside(Linkage::StackSize));
    }
    let linking = sake_macho::linking(exe).map_err(|refused| outside(Linkage::Table(refused)))?;
    let library = libsystem::library(LIBRARY);
    let symbol = |name: &[u8]| library.find(name).map(|at| LIBRARY.saturating_add(len64(at)));
    let writes = bind::writes(&linking, image.slide, symbol).map_err(|unbound| {
        outside(match unbound {
            Unbound::Library(name) => Linkage::Library(Name::new(name)),
            Unbound::Symbol(name) => Linkage::Symbol(Name::new(name)),
            Unbound::Source(name) => Linkage::Source(Name::new(name)),
        })
    })?;
    Ok(Linked { writes, library })
}

impl Linked {
    /// 実行ファイルを置いたメモリに libSystem を置き、番地を書き、`main` を呼ぶ直前のレジスタと RSP を返す。`arguments` は
    /// 始めのスタックの、引数の数の番地。
    ///
    /// # 契約
    /// - 拒む: 書けない番地と重なる置き場所は対応範囲の外、書いた後で戻り先を置けなければ SIGKILL
    /// - 後: `main(argc, argv, envp, apple)` を、戻り値で終わる戻り先を積んで呼ぶ形。`__DATA_CONST` は読むだけ @test(a_dynamic_command_calls_libsystem)
    /// - 変える: memory, files
    /// - 失敗: 変えうる memory, files — 始める前なので、実行は終わる
    ///
    /// 篩型で絞らない: 番地はどの値でも (書けなければ拒む)
    pub(crate) fn apply<R: Region, S: Store>(&self, memory: &mut ProcessMemory<'_, R>, files: &mut Files<S>, image: &Image<'_>, contents: &Contents<'_>, arguments: u64) -> Result<(Registers, u64), End> {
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
        if let Some((start, end)) = image.sealed {
            memory.protect(start, end.saturating_sub(start), READ).map_err(|_| outside(Linkage::Unwritable))?;
        }
        // 呼ぶ直前の RSP は 16 の倍数で、入口では戻り先の分だけ下
        let pointer = (arguments & !15).saturating_sub(8);
        let back = LIBRARY.saturating_add(len64(self.library.main_return));
        if memory.copy_out(files, pointer, &back.to_le_bytes())? < 8 {
            return Err(End::Signaled(Signal::Kill));
        }
        let past = |at: u64, list: &[&[u8]]| at.saturating_add(len64(list.len()).saturating_add(1).saturating_mul(8));
        let argv = arguments.saturating_add(8);
        let envp = past(argv, contents.arguments);
        let apple = past(envp, contents.environment);
        // (`getenv` は libSystem のデータの頁の番地から環境を読む)
        let slot = LIBRARY.saturating_add(len64(libsystem::PAGE.saturating_add(libsystem::ENVIRONMENT)));
        if memory.copy_out(files, slot, &envp.to_le_bytes())? < 8 {
            return Err(outside(Linkage::Unwritable));
        }
        let mut general = [0; 16];
        let [_, _, rcx, rdx, rdi, rsi, _, rsp, ..] = &mut general;
        (*rdi, *rsi, *rdx, *rcx, *rsp) = (len64(contents.arguments.len()), argv, envp, apple, pointer);
        Ok((Registers { general, flags: 0 }, pointer))
    }
}
