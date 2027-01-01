//! 実行ファイルと最初のスタックを置く。

use sake_guestmem::region::Region;
use sake_linux_core::maps::Backing;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::abort::Abort;
use sake_process::areas::{Area, Kind};
use sake_process::space::{PAGE_BYTES, page_down, page_up};
use kome::{Access, Prot};

use super::{ProcessMemory, STACK_EXTRA, Strings, align_down, read_executes};
use crate::elf::{Addressing, Image, Malformed, Program, Segment, StackMark};
use crate::end::{End, state};
use crate::program::Sources;
use crate::stack::{Stack, Start};

impl<R: Region> ProcessMemory<'_, R> {
    /// 空のアドレス空間にプログラムを置き、その始まりと、実行ファイルのスタックの印を返す。番地の決まっていない実行ファイルは、
    /// 動的リンカと使うものは [`Abi::relocation_base`] に、使わないものと動的リンカは mmap と同じ所 (高い空き) に置く。
    ///
    /// # 契約
    /// - 拒む: 区画が重なるか番地の範囲に入らないなら `End::BadImage`、kome の失敗と資源の上限なら `End`
    /// - 後: 区画の内容と続く 0 のページがある。brk は実行ファイルの終わりをページへ切り上げた所 (動的リンカの無い、番地の
    ///   決まっていないものは [`Abi::relocation_base`]) から始まる @test(sort_orders_like_linux) @test(dynamic_programs_start_like_linux)
    /// - 失敗: 変えうる self — 途中まで置いて止まる
    pub(crate) fn place_program(&mut self, program: Program, sources: Sources) -> Result<(Start, StackMark), End> {
        let Program { main, interpreter } = program;
        let abi = self.layout.abi;
        let relative = main.addressing == Addressing::Relative;
        let at = match (relative, interpreter.is_some()) {
            (false, _) => None,
            (true, true) => Some(align_down(abi.relocation_base(), main.align)),
            (true, false) => Some(self.room_for(&main, main.align)?),
        };
        let main = self.put(main, at)?;
        self.layout.code = main.code;
        self.layout.data = main.data;
        self.layout.read_executes = read_executes(abi, main.stack);
        let top = page_up(if relative && interpreter.is_none() { abi.relocation_base() } else { main.end });
        (self.layout.break_start, self.layout.break_now) = (top, top);
        self.place_image(&main.segments, sources.main)?;
        let mut start = Start { first: main.entry, entry: main.entry, headers: main.headers, header_count: main.header_count, base: 0 };
        if let Some(interpreter) = interpreter {
            let at = match interpreter.addressing {
                Addressing::Fixed => None,
                Addressing::Relative => Some(self.room_for(&interpreter, 0)?),
            };
            // (AT_BASE は、番地 0 に当たる所)
            let base = at.map(|at| at.saturating_sub(interpreter.extent().start)).absent(Absent::Omitted, 0);
            let interpreter = self.put(interpreter, at)?;
            let taken = interpreter.extent();
            if self.layout.areas.overlaps(&(taken.start..taken.end)) {
                return Err(End::BadImage(Malformed::Overlap));
            }
            self.place_image(&interpreter.segments, sources.interpreter)?;
            start.first = interpreter.entry;
            start.base = base;
        }
        Ok((start, main.stack))
    }

    /// `image` の全ての区画が入る高い空きの先頭を、`align` の境へ下げた所 (Linux の load_elf_binary と同じく、空きは
    /// 区画の分だけ探してから下げる)。下げた先は、探した空きより低く、空いている。
    fn room_for(&self, image: &Image, align: u64) -> Result<u64, End> {
        let extent = image.extent();
        let found = self.free(extent.end.saturating_sub(extent.start)).ok_or(End::BadImage(Malformed::Segment))?;
        Ok(align_down(found, align))
    }

    /// `image` の最初の区画が `at` に来るようにずらす (`None` は番地の決まったもの)。
    fn put(&self, image: Image, at: Option<u64>) -> Result<Image, End> {
        let bias = at.map(|at| at.saturating_sub(image.extent().start)).absent(Absent::Omitted, 0);
        image.moved(bias, self.layout.abi).ok_or(End::BadImage(Malformed::Segment))
    }

    /// 空のアドレス空間に、イメージの区画 `segments` を置く。
    fn place_image(&mut self, segments: &[Segment], file: Option<u32>) -> Result<(), End> {
        for segment in segments {
            self.place_segment(segment, file)?;
        }
        Ok(())
    }

    /// 実行ファイルの区画を置く。
    fn place_segment(&mut self, segment: &Segment, file: Option<u32>) -> Result<(), End> {
        let start = segment.start;
        let middle = start.saturating_add(len64(segment.contents.len()));
        let end = middle.saturating_add(segment.zeroes);
        let prot = if self.layout.read_executes && segment.prot.allows(Access::Read) { segment.prot.with(Access::Execute) } else { segment.prot };
        if start < middle {
            self.space.place(&(start..middle), prot, &segment.contents)?.map_err(Abort::Limit)?;
            let kind = Kind::Object(self.layout.number());
            self.layout.areas.insert(Area { start, end: middle, prot, kind, locked: false });
            if let Some(file) = file {
                self.layout.backings.set(&(start..middle), Backing { file, offset: segment.offset, shown: None });
            }
        }
        if middle < end {
            self.layout.areas.insert(Area { start: middle, end, prot, kind: Kind::Private, locked: false });
        }
        Ok(())
    }

    /// CPU がシグナルの関数から戻る命令のページを持つなら、mmap と同じ所に置く (Linux の arch_setup_additional_pages)。
    ///
    /// # 契約
    /// - 拒む: 置ける空きが無いか、資源の上限か kome の失敗なら `End`
    /// - 後: 命令を持つ CPU では、読めて実行できる `[vdso]` のページ @test(handlers_run_like_linux)
    /// - 失敗: 変えうる self — 場所を取った後で資源が尽きる
    pub(crate) fn place_trampoline(&mut self) -> Result<(), End> {
        let Some(code) = self.layout.abi.trampoline() else { return Ok(()) };
        let start = self.free(PAGE_BYTES).ok_or(End::BadImage(Malformed::Segment))?;
        let (end, prot) = (start.saturating_add(PAGE_BYTES), Prot::READ.with(Access::Execute));
        let mut page = code.to_vec();
        page.resize(usize::try_from(PAGE_BYTES).map_err(|_| state("ページがこの機械で扱えない大きさ"))?, 0);
        self.space.place(&(start..end), prot, &page)?.map_err(Abort::Limit)?;
        self.layout.areas.insert(Area { start, end, prot, kind: Kind::Vdso, locked: false });
        self.layout.trampoline = start;
        Ok(())
    }

    /// 戻る命令のページの番地。置かない CPU は 0。
    pub(crate) const fn trampoline(&self) -> u64 {
        self.layout.trampoline
    }

    /// 最初のスタック `stack` を置く。`mark` は実行ファイルのスタックの印。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルと重なるか資源の上限か kome の失敗なら `End`
    /// - 後: 文字列のページから 128 KiB 下から利用者の番地の終わりまでが下へ伸びるスタックで、内容がある @test(the_first_stack_is_the_one_linux_makes)
    /// - 失敗: 変えうる self — 置いた後で書けずに止まる
    pub(crate) fn place_stack(&mut self, stack: &Stack, mark: StackMark) -> Result<(), End> {
        let end = self.layout.abi.task_end();
        let wanted = page_down(stack.strings).saturating_sub(STACK_EXTRA);
        let start = wanted.max(end.saturating_sub(self.layout.stack_limit.bytes())).min(page_down(stack.pointer));
        let runs = self.layout.read_executes || mark == StackMark::Executable;
        let prot = if runs { Prot::READ_WRITE_EXECUTE } else { Prot::READ_WRITE };
        if self.layout.areas.overlaps(&(start..end)) {
            return Err(End::BadImage(Malformed::Overlap));
        }
        self.layout.areas.insert(Area { start, end, prot, kind: Kind::Stack, locked: false });
        self.layout.strings = Strings { at: stack.strings, arguments: stack.arguments, environment: stack.environment };
        self.layout.stack = stack.pointer;
        if self.copy_out(stack.pointer, &stack.bytes)? == stack.bytes.len() { Ok(()) } else { Err(state("置いたばかりのスタックへ書けない")) }
    }
}
