// プロセスを指す記述子 (pidfd) の場面。process.c が取り込む。版で答えの替わる所 (終わったプロセスを受け取った後の poll の POLLHUP、
// fstat の種類、長でないスレッドの番号の errno) は聞かない。

enum { CALL_PIDFD_SEND_SIGNAL = 424, CALL_PIDFD_OPEN = 434, PIDFD_NONBLOCKING = 04000 };

static sword pidfd_open(sword process, word flags) { return call3(CALL_PIDFD_OPEN, (word)process, flags, 0); }
static sword pidfd_kill(sword fd, int signal, word flags) { return call4(CALL_PIDFD_SEND_SIGNAL, (word)fd, (word)signal, 0, flags); }

// poll の答えのうち POLLIN があるか。
static void pidfd_polled(const char *name, sword fd, long milliseconds) {
    struct {
        int fd;
        short events, returned;
    } asked = {(int)fd, 1, 0};
#ifdef __aarch64__
    long time[2] = {milliseconds / 1000, milliseconds % 1000 * 1000000};
    number(name, call5(CALL_PPOLL, (word)&asked, 1, (word)time, 0, 8));
#else
    number(name, call3(CALL_POLL, (word)&asked, 1, (word)milliseconds));
#endif
    number(" readable", asked.returned & 1);
}

static void pidfds(void) {
    for (word fd = 3; fd < 64; fd++) call3(CALL_CLOSE, fd, 0, 0);
    number("negative", pidfd_open(-1, 0));
    number("zero", pidfd_open(0, 0));
    number("nobody", pidfd_open(4000000, 0));
    number("unknown flag", pidfd_open(call3(CALL_GETPID, 0, 0, 0), 1));
    sword own = pidfd_open(call3(CALL_GETPID, 0, 0, 0), 0);
    number("own", own >= 0);
    waited("wait for itself", 3, own, 4);

    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        call3(CALL_READ, (word)ends[0], (word)&byte, 1);
        pause_for(100);
        leave(7);
    }
    sword fd = pidfd_open(child, 0);
    sword quick = pidfd_open(child, PIDFD_NONBLOCKING);
    number("closes on exec", call3(CALL_FCNTL, (word)fd, 1, 0));
    number("access", call3(CALL_FCNTL, (word)fd, 3, 0) & 04003);
    number("nonblocking access", call3(CALL_FCNTL, (word)quick, 3, 0) & 04003);
    static char path[] = "/proc/self/fd/00", link[64];
    path[14] = (char)('0' + fd / 10), path[15] = (char)('0' + fd % 10);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)link, 63);
    if (got > 0) put(link, (word)got), put("\n", 1);
    char byte;
    number("read", call3(SYS_read, (word)fd, (word)&byte, 1));
    number("write", call3(SYS_write, (word)fd, (word)"x", 1));
    number("seek", call3(CALL_LSEEK, (word)fd, 0, 0));
    pidfd_polled("running", fd, 0);
    waited("nonblocking wait", 3, quick, 4);
    waited("no hang", 3, fd, 5);
    waited("not a pidfd", 3, ends[0], 4);
    waited("closed", 3, 60, 4);
    number("probe", pidfd_kill(fd, 0, 0));
    number("bad signal", pidfd_kill(fd, 100, 0));
    number("bad flags", pidfd_kill(fd, 0, 64));
    number("signal to a pipe", pidfd_kill(ends[0], 0, 0));
    number("signal to nothing", pidfd_kill(60, 0, 0));
    // 子が終わるまで眠って待つ。
    static struct epoll_record records[2];
    int poll = (int)call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    watched(poll, 1, (int)quick, POLL_IN, 5);
    call3(SYS_write, (word)ends[1], (word)"x", 1);
    number("woken", six(CALL_EPOLL_PWAIT, (word)poll, (word)records, 2, 30000, 0, 8));
    number(" data", (sword)records[0].data);
    number(" readable", records[0].events & POLL_IN);
    pidfd_polled("ended", fd, 30000);
    number("probe the ended", pidfd_kill(fd, 15, 0));
    number("open the ended", pidfd_open(child, 0) >= 0);
    waited("kept", 3, fd, 0x1000004);
    waited("taken", 3, quick, 4);
    waited("again", 3, fd, 4);
    number("probe the taken", pidfd_kill(fd, 0, 0));
    number("open the taken", pidfd_open(child, 0));

    sword sleeper = fork_process();
    if (sleeper == 0) {
        pause_for(30000);
        leave(0);
    }
    sword held = pidfd_open(sleeper, 0);
    number("kill", pidfd_kill(held, 9, 0));
    waited("killed", 3, held, 4);
    pidfd_polled("after the kill", held, 0);
}
