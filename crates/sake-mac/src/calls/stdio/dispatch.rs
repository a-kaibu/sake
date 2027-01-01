//! 番号で呼ばれた関数を、引数を渡して実行する。

use sake_mac_core::advice::Call;
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::Refusal;
use sake_guestmem::region::Region;
use sake_mac_core::number::Number;
use sake_mac_core::thread::Key;
use sake_mac_core::stdio::Function;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};
use sake_mac_core::thread::Destructor;
use super::math::Libm;
use super::super::{Service, Stop, errno, int};
use crate::end::Case;
use super::{Done, EOF, LONGEST, NO_MEMORY, Target};

/// 基数の引数 (`int`)。
const fn base(register: u64) -> i32 {
    let [a, b, c, d, ..] = register.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    pub(super) fn hosted(&mut self, cpu: &Cpu, function: Function) -> Result<Done, Stop> {
        // (libSystem の関数は、四つめの引数を R10 に移して呼ぶ)
        let [first, second, third, fourth] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10].map(|reg| cpu.reg(reg));
        if let Function::Sort | Function::Sorted = function {
            return if function == Function::Sort { self.sort_start(first, second, third, fourth) } else { self.sort_next(first) };
        }
        if function == Function::Assert {
            return self.assertion(first, second, third, fourth);
        }
        let value = match function {
            Function::UnwindRaise => return self.unwind_raise(cpu, first),
            Function::UnwindResume => return self.unwind_resume(cpu, first),
            Function::UnwindBacktrace => return self.unwind_backtrace(cpu, first, second),
            Function::UnwindDelete => return self.unwind_delete(cpu, first),
            Function::UnwindAnswered => return self.unwind_answered(first),
            Function::UnwindGetGr => self.unwind_register(first, second),
            Function::UnwindSetGr => self.unwind_set_register(first, second, third),
            Function::UnwindGetIp => self.unwind_ip(first),
            Function::UnwindGetIpInfo => self.unwind_ip_info(first, second),
            Function::UnwindSetIp => self.unwind_set_ip(first, second),
            Function::UnwindGetCfa => self.unwind_cfa(first),
            Function::UnwindGetRegionStart => self.unwind_region_start(first),
            Function::UnwindGetLsda => self.unwind_lsda(first),
            // (macOS の libunwind はここで止まるが、出すものを確かめていない)
            Function::UnwindRelativeBase => Err(Stop::Unmeasured(Case::Unwind)),
            Function::Signal => match self.set_handler(int(first), second) {
                Err(Stop::Errno(error)) => self.set_errno(error).map(|()| u64::MAX),
                other => other,
            },
            Function::ThreadMask => self.thread_mask(int(first), second, third),
            Function::Printf => self.formatted(cpu, Target::Standard(1), first, &[Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9]),
            Function::Fprintf => {
                let target = self.writable(first)?;
                self.formatted(cpu, target, second, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9])
            }
            Function::Puts => {
                // (文字列と改行は別の一つ分)
                let text = self.whole(first)?;
                self.print_standard(1, &text)?;
                self.print_standard(1, b"\n")?;
                Ok(u64::from(b'\n'))
            }
            Function::Fputs => {
                let target = self.stream(second)?;
                let text = self.whole(first)?;
                if !self.writes(target)? {
                    return self.set_errno(errno(Refusal::BadDescriptor)).map(|()| Done::Value(EOF));
                }
                match (self.print(target, &text), target) {
                    (Ok(()), _) => Ok(len64(text.len())),
                    (Err(Stop::Errno(error)), Target::Standard(2)) => self.refused_output(2, error),
                    (Err(stop), _) => Err(stop),
                }
            }
            Function::Putchar => {
                let [byte, ..] = first.to_le_bytes();
                self.print_standard(1, &[byte])?;
                Ok(u64::from(byte))
            }
            Function::Fputc => {
                let target = self.writable(second)?;
                let [byte, ..] = first.to_le_bytes();
                self.print(target, &[byte])?;
                Ok(u64::from(byte))
            }
            Function::Fwrite => {
                let target = self.writable(fourth)?;
                let total = second.checked_mul(third).and_then(|total| usize::try_from(total).ok()).filter(|total| *total <= LONGEST);
                let total = total.ok_or(Stop::Unmeasured(Case::Format))?;
                if total == 0 {
                    return Ok(Done::Value(0));
                }
                let data = self.take(first, total)?;
                if data.len() < total {
                    return Err(Stop::Unmeasured(Case::Address));
                }
                self.print(target, &data)?;
                Ok(third)
            }
            Function::Fflush => self.fflush(first),
            // (終わる前の書き出し。失敗しても終わり方は変わらない)
            Function::Flush => self.flush_all().map(|()| u64::from(function.number())),
            // (macOS は溜めた分を書かずに終わる)
            Function::Smashed => Ok(u64::from(function.number())),
            Function::Malloc => self.allocate(first),
            Function::Calloc => match first.checked_mul(second) {
                Some(total) => {
                    let at = self.allocate(total)?;
                    if at != 0 {
                        self.clear(at, total)?;
                    }
                    Ok(at)
                }
                None => self.set_errno(NO_MEMORY).map(|()| 0),
            },
            Function::Realloc => self.reallocate(first, second),
            Function::Free => {
                // (塊でない番地を返すと、溜めた分を書いて `abort` する)
                if first != 0 && !self.libc.heap.release(first) {
                    self.flush_all()?;
                    return Ok(Done::Abort);
                }
                Ok(0)
            }
            Function::Syslog => self.logged(cpu, first, second),
            Function::MachAbsoluteTime => Ok(self.uptime()),
            Function::MachTimebase => self.timebase(first),
            Function::Snprintf => self.formatted_into(cpu, first, second, third, &[Reg::R10, Reg::R8, Reg::R9]),
            Function::Vsnprintf => self.listed_into(first, second, third, fourth),
            Function::Setlocale => self.set_locale(first, second),
            Function::Pathconf => self.path_limit(first, second),
            Function::Realpath => self.real_path(first, second),
            Function::Sprintf => self.formatted_into(cpu, first, u64::MAX, second, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9]),
            Function::Strtol => self.converted(first, Some(second), base(third), Number::signed),
            Function::Strtoul => self.converted(first, Some(second), base(third), Number::unsigned),
            Function::Atol => self.converted(first, None, 10, Number::signed),
            // (`atoi` は `int` に切り詰める)
            Function::Atoi => self.converted(first, None, 10, Number::signed).map(|value| value & u64::from(u32::MAX)),
            Function::Strdup => self.duplicate(first),
            Function::Getenv => self.variable(first),
            Function::Fopen => self.open_stream(first, second),
            Function::Fdopen => self.adopt_stream(first, second),
            Function::Fclose => self.close_stream(first),
            Function::Fileno => self.descriptor(first),
            Function::Atexit => {
                self.libc.handlers.push(first);
                Ok(0)
            }
            Function::Getchar => self.get(self.libc.input),
            Function::Ungetc => self.unget(first, second),
            // (上で返している)
            Function::Sort | Function::Sorted => Err(Stop::End(crate::end::state("qsort の呼び出し"))),
            Function::Assert => Err(Stop::End(crate::end::state("assert の呼び出し"))),
            Function::NextHandler => Ok(self.libc.handlers.pop().absent(Absent::Empty, 0)),
            Function::Sysconf => self.configured(first),
            Function::Getentropy => self.entropy(first, second),
            Function::PthreadSelf => Ok(self.current_thread()),
            Function::StackAddress => self.stack_top(first),
            Function::StackBytes => self.stack_bytes(first),
            Function::SetName => self.name_thread(first),
            Function::AttributesInit => self.attributes_made(first),
            Function::AttributesDestroy => self.attributes_gone(first),
            Function::AttributesSetType => self.attributes_typed(first, second),
            Function::MutexInit => self.mutex_made(first, second),
            Function::MutexDestroy => self.mutex_gone(first),
            Function::MutexLock => return self.mutex_locked(first),
            Function::MutexTryLock => self.mutex_tried(first),
            Function::MutexUnlock => self.mutex_unlocked(first),
            Function::ClockGettime => self.clock_time(first, second),
            Function::Nanosleep => return self.slept(first),
            Function::PosixMemalign => self.aligned_block(first, second, third),
            Function::Madvise => self.advised(Call::Madvise, first, second, third),
            Function::PosixMadvise => self.advised(Call::Posix, first, second, third),
            Function::SigEmptySet => self.set_emptied(first),
            Function::SigAddSet => self.set_added(first, second),
            Function::StrerrorR => self.described_into(first, second, third),
            Function::ToLower => Ok(Self::lower(first)),
            Function::ExecutablePath => self.executable_path(first, second),
            Function::ThreadAttrInit => self.thread_attributes_made(first),
            Function::ThreadAttrDestroy => self.thread_attributes_gone(first),
            Function::ThreadAttrStackSize => self.stack_sized(first, second),
            Function::ThreadDetach => self.detach_thread(first),
            Function::Opendir => self.open_directory(first),
            Function::Readdir => self.next_entry(first),
            Function::ReaddirR => self.next_entry_into(first, second, third),
            Function::Dirfd => self.directory_descriptor(first),
            Function::Closedir => self.close_directory(first),
            Function::Getcwd => self.working_directory(first, second),
            Function::Uname => self.host_names(first),
            Function::Gethostname => self.host_name(first, second),
            Function::ImageCount => Ok(1),
            Function::ImageHeader => Ok(if first == 0 { self.libc.loaded.header } else { 0 }),
            Function::ImageName => self.image_name(first),
            Function::ImageSlide => Ok(if first == 0 { self.libc.loaded.slide } else { 0 }),
            Function::Dlsym => self.symbol(first, second),
            Function::GetpwuidR => self.password_entry(first, (second, third), (fourth, cpu.reg(Reg::R8))),
            Function::SemaphoreCreate => self.semaphore_made(first),
            Function::SemaphoreSignal => self.semaphore_signalled(first),
            Function::SemaphoreWait => return self.semaphore_waited(first, second),
            Function::DispatchTime => self.dispatched_time(first, second),
            Function::DispatchRelease => return self.released(first),
            Function::TlvAddress => return self.thread_variable(first),
            Function::TlvAtexit => {
                self.libc.local.variables.later(Destructor { at: first, value: second });
                Ok(0)
            }
            Function::NextTlvHandler => return Ok(self.next_variable_function()),
            Function::Fgetc => self.get(first),
            Function::Fgets => self.line(first, second, third),
            Function::Fread => self.fread(first, second, third, fourth),
            Function::Fseek => self.position(first, second, third),
            Function::Ftell => self.tell(first),
            Function::Feof => self.indicator(first, |stream| stream.ended, |_| false),
            Function::Ferror => self.indicator(first, |stream| stream.failed, |failed| failed),
            Function::Clearerr => self.clear_indicators(first),
            Function::KeyCreate => self.create_key(first, second),
            Function::SetSpecific => Ok(if self.libc.local.specific.set(&self.libc.keys, Key(first), second) { 0 } else { u64::from(errno(Refusal::Invalid)) }),
            // (作っていない鍵の場所には、何も置かれていない)
            Function::GetSpecific => Ok(self.libc.local.specific.get(&self.libc.keys, Key(first)).absent(Absent::NotFound, 0)),
            Function::Rand => Ok(self.random()),
            Function::Strerror => self.describe(first),
            Function::Perror => self.complain(first),
            Function::Time => self.time(first),
            Function::Gettimeofday => self.time_of_day(first, second),
            Function::ThreadCreate => return self.create_thread(cpu, first, second),
            Function::ThreadJoin => return self.join_thread(first, second),
            Function::ThreadDestructor => return Ok(self.destructor()),
            Function::ThreadOver => return self.thread_over(first),
            Function::ThreadYield => return Ok(Done::Yield),
            Function::Gmtime => self.broken_down(first, second),
            Function::Timegm => self.summed(first),
            Function::Strftime => self.dated(first, second, third, fourth),
            Function::Strptime => self.parsed(first, second, third),
            Function::Dirname => self.directory(first),
            Function::Fma => return self.math(cpu, Libm::Fma),
            Function::Fmod => return self.math(cpu, Libm::Fmod),
            Function::Remainder => return self.math(cpu, Libm::Remainder),
            Function::Frexp => return self.math(cpu, Libm::Frexp),
            Function::Ldexp => return self.math(cpu, Libm::Ldexp),
            Function::Scalbln => return self.math(cpu, Libm::Scalbln),
            Function::Scalb => return self.math(cpu, Libm::Scalb),
            Function::Modf => return self.math(cpu, Libm::Modf),
            Function::Nextafter => return self.math(cpu, Libm::Nextafter),
            Function::Nexttoward => return self.math(cpu, Libm::Nexttoward),
            Function::Fdim => return self.math(cpu, Libm::Fdim),
            Function::Logb => return self.math(cpu, Libm::Logb),
            Function::UnidentifiedMath => return Err(Stop::Unmeasured(Case::Math)),
        }?;
        Ok(Done::Value(value))
    }
}
