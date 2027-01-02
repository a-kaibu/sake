// シグナルを記述子で読む (`signalfd`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_SIGNALFD4 = 74, CALL_OWN_TKILL = 130 };
#elif defined(__x86_64__)
enum { CALL_SIGNALFD4 = 289, CALL_OWN_TKILL = 200, CALL_SIGNALFD = 282 };
#else
enum { CALL_SIGNALFD4 = 327, CALL_SIGNALFD = 321, CALL_OWN_TKILL = 238 };
#endif

// `signalfd_siginfo`。
struct signal_record {
    u32 number, error, code, process, user, fd, timer, band, overrun, trap, status, value;
    u64 pointer, user_time, system_time, address;
    u8 rest[48];
};

#define BIT(number) (1ull << ((number) - 1))

static unsigned long long watched_signals = BIT(2) | BIT(9) | BIT(10) | BIT(12) | BIT(17) | BIT(40);

static sword signal_file(sword fd, const unsigned long long *set, word size, word flags) { return call4(CALL_SIGNALFD4, (word)fd, (word)set, size, flags); }

static void signal_self(int signal) { call3(CALL_KILL, call3(CALL_GETPID, 0, 0, 0), (word)signal, 0); }

// 読んで、読めた分を書く。`self` は呼んだプロセスの番号。
static void read_signals(sword fd, word length) {
    static struct signal_record records[4];
    for (word at = 0; at < sizeof records; at++) ((u8 *)records)[at] = 0xab;
    sword got = call3(CALL_READ, (word)fd, (word)records, length);
    number("read", got);
    sword self = call3(CALL_GETPID, 0, 0, 0);
    for (sword at = 0; at < got / 128; at++) {
        struct signal_record *record = &records[at];
        number(" signal", record->number);
        number(" error", record->error);
        number(" code", (int)record->code);
        number(" own", record->process == (u32)self);
        number(" user", record->user);
        number(" fd", record->fd);
        number(" timer", record->timer);
        number(" status", record->status);
        number(" value", record->value);
        number(" pointer", (sword)record->pointer);
        number(" address", (sword)record->address);
    }
}

static void signal_file_refusals(void) {
    number("bad size", signal_file(-1, &watched_signals, 4, 0));
    number("bad flags", signal_file(-1, &watched_signals, 8, 1));
    number("no set", signal_file(-1, 0, 8, 0));
    number("closed", signal_file(99, &watched_signals, 8, 0));
    number("not a signal file", signal_file(1, &watched_signals, 8, 0));
}

static void signal_file_reads(sword fd) {
    static u8 bytes[32] = {1};
    call3(CALL_DUP3, (word)fd, 50, 0);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)"/proc/self/fd/50", (word)bytes, sizeof bytes - 1);
    bytes[got > 0 ? got : 0] = 0;
    text((const char *)bytes);
    text("\n");
    call3(CALL_CLOSE, 50, 0, 0);
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0) & ~(word)0100000);
    number("readable", readable((int)fd, 0));
    read_signals(fd, 512);
    read_signals(fd, 127);
    read_signals(fd, 0);
    number("write", call3(CALL_WRITE, (word)fd, (word)bytes, 8));
    number("lseek", call3(CALL_LSEEK, (word)fd, 5, 0));
    signal_self(12);
    signal_self(10);
    signal_self(10);
    number("readable", readable((int)fd, 0));
    read_signals(fd, 200);
    read_signals(fd, 512);
    read_signals(fd, 512);
    signal_self(10);
    call3(CALL_OWN_TKILL, call3(CALL_GETPID, 0, 0, 0), 2, 0);
    signal_self(40);
    signal_self(40);
    read_signals(fd, 512);
    // 写せなければ、取り出した一つは失われる。
    signal_self(10);
    signal_self(12);
    number("bad buffer", call3(CALL_READ, (word)fd, 1, 256));
    read_signals(fd, 512);
}

static void signal_file_masks(sword fd) {
    static unsigned long long only = BIT(12);
    signal_self(10);
    number("replaced", signal_file(fd, &only, 8, 0) == fd);
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0) & ~(word)0100000);
    number("readable", readable((int)fd, 0));
    read_signals(fd, 128);
    number("restored", signal_file(fd, &watched_signals, 8, 0) == fd);
    read_signals(fd, 128);
    sword watch = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    number("watch", watched((int)watch, 1, (int)fd, 1, 7));
    harvested("before", (int)watch, 1, 0);
    signal_self(10);
    harvested("woken", (int)watch, 1, 0);
    harvested("still", (int)watch, 1, 0);
    read_signals(fd, 128);
    harvested("after", (int)watch, 1, 0);
    call3(CALL_CLOSE, (word)watch, 0, 0);
}

static void signal_file_processes(sword fd) {
    // 残っているシグナルはプロセスごとで、写したプロセスは自分のものを読む。
    signal_self(10);
    sword child = fork_process();
    if (child == 0) {
        read_signals(fd, 512);
        signal_self(12);
        read_signals(fd, 512);
        leave(3);
    }
    reap(child);
    read_signals(fd, 512);
    sword waiting = signal_file(-1, &watched_signals, 8, 02000000);
    number("descriptor flags", call3(CALL_FCNTL, (word)waiting, 1, 0));
    sword parent = call3(CALL_GETPID, 0, 0, 0);
    child = fork_process();
    if (child == 0) {
        pause_for(30);
        call3(CALL_KILL, (word)parent, 10, 0);
        pause_for(30);
        leave(5);
    }
    read_signals(waiting, 128);
    read_signals(waiting, 512);
    reap(child);
    call3(CALL_CLOSE, (word)waiting, 0, 0);
}

static void signal_descriptors(void) {
    call4(CALL_SIGPROCMASK, 0, (word)&watched_signals, 0, 8);
    signal_file_refusals();
    sword fd = signal_file(-1, &watched_signals, 8, 04000);
    signal_file_reads(fd);
    signal_file_masks(fd);
    signal_file_processes(fd);
    call3(CALL_CLOSE, (word)fd, 0, 0);
#ifndef __aarch64__
    fd = call3(CALL_SIGNALFD, (word)-1, (word)&watched_signals, 8);
    signal_self(12);
    read_signals(fd, 128);
    call3(CALL_CLOSE, (word)fd, 0, 0);
#endif
}
