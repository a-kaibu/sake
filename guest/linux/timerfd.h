// 記述子で読むタイマー (`timerfd`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_TIMERFD_CREATE = 85, CALL_TIMERFD_SETTIME = 86, CALL_TIMERFD_GETTIME = 87, CALL_MONOTONIC = 113 };
#elif defined(__x86_64__)
enum { CALL_TIMERFD_CREATE = 283, CALL_TIMERFD_SETTIME = 286, CALL_TIMERFD_GETTIME = 287, CALL_MONOTONIC = 228 };
#else
enum { CALL_TIMERFD_CREATE = 322, CALL_TIMERFD_SETTIME = 325, CALL_TIMERFD_GETTIME = 326, CALL_MONOTONIC = 265, CALL_TIMERFD_GETTIME64 = 410, CALL_TIMERFD_SETTIME64 = 411 };
#endif

// `itimerspec`: 間隔の秒とナノ秒、次の時刻の秒とナノ秒。
struct timer_spec { long every_seconds, every_nanos, seconds, nanos; };

static sword new_timer(word clock, word flags) { return call3(CALL_TIMERFD_CREATE, clock, flags, 0); }

static sword arm_timer(sword fd, word flags, long every_seconds, long every_nanos, long seconds, long nanos) {
    struct timer_spec spec = {every_seconds, every_nanos, seconds, nanos};
    return call4(CALL_TIMERFD_SETTIME, (word)fd, flags, (word)&spec, 0);
}

// 残り。次の時刻は、秒の切り上げで書く (読むまでの長さに依らないように)。
static void timer_left(const char *name, const struct timer_spec *spec) {
    number(name, spec->seconds + (spec->nanos > 0));
    number("every", spec->every_seconds);
    number("every nanos", spec->every_nanos);
}

static void show_timer(sword fd) {
    struct timer_spec spec = {-1, -1, -1, -1};
    number("get", call3(CALL_TIMERFD_GETTIME, (word)fd, (word)&spec, 0));
    timer_left("left", &spec);
}

// 読んだ数を書く。読めなければ失敗の番号。
static sword timer_ticks(sword fd) {
    unsigned long long ticks[2] = {0, 0};
    sword got = call3(CALL_READ, (word)fd, (word)ticks, sizeof ticks);
    number("read", got);
    return got < 0 ? got : (sword)ticks[0];
}

// 時計 `clock` の今から `milliseconds` (1 秒未満で、負もある) ずらした時刻に掛ける。
static sword arm_at(sword fd, word clock, long milliseconds, long every_nanos) {
    long time[2] = {0, 0};
    call3(CALL_MONOTONIC, clock, (word)time, 0);
    long seconds = time[0], nanos = time[1] + milliseconds * 1000000;
    if (nanos < 0) seconds -= 1, nanos += 1000000000;
    if (nanos >= 1000000000) seconds += 1, nanos -= 1000000000;
    return arm_timer(fd, 1, 0, every_nanos, seconds, nanos);
}

static void timer_refusals(void) {
    number("unknown clock", new_timer(2, 0));
    number("unknown flags", new_timer(1, 1));
    number("waking clock", new_timer(8, 0));
    sword fd = new_timer(1, 04000);
    static u8 bytes[32] = {1};
    number("unarmed", timer_ticks(fd));
    number("short", call3(CALL_READ, (word)fd, (word)bytes, 7));
    number("write", call3(CALL_WRITE, (word)fd, (word)bytes, 8));
    number("write nothing", call3(CALL_WRITE, (word)fd, (word)bytes, 0));
    number("lseek", call3(CALL_LSEEK, (word)fd, 10, 0));
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0) & ~(word)0100000);
    call3(CALL_DUP3, (word)fd, 50, 0);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)"/proc/self/fd/50", (word)bytes, sizeof bytes - 1);
    bytes[got > 0 ? got : 0] = 0;
    text((const char *)bytes);
    text("\n");
    number("bad nanos", arm_timer(fd, 0, 0, 0, 0, 1000000000));
    number("bad interval", arm_timer(fd, 0, 0, -1, 0, 0));
    number("bad flags", arm_timer(fd, 4, 0, 0, 1, 0));
    number("cancel flag", arm_timer(fd, 2, 0, 0, 0, 0));
    number("no value", call4(CALL_TIMERFD_SETTIME, (word)fd, 0, 0, 0));
    number("closed", arm_timer(49, 0, 0, 0, 1, 0));
    number("not a timer", arm_timer(1, 0, 0, 0, 1, 0));
    number("get closed", call3(CALL_TIMERFD_GETTIME, 49, (word)bytes, 0));
    call3(CALL_CLOSE, 50, 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void timer_settings(void) {
    sword fd = new_timer(1, 04000);
    struct timer_spec spec = {0, 0, 0, 0}, old = {-1, -1, -1, -1};
    show_timer(fd);
    // 止めても間隔は残る。
    number("stopped", arm_timer(fd, 0, 5, 7, 0, 0));
    show_timer(fd);
    spec.every_seconds = 7, spec.seconds = 100;
    number("armed", call4(CALL_TIMERFD_SETTIME, (word)fd, 0, (word)&spec, (word)&old));
    timer_left("old", &old);
    show_timer(fd);
    number("armed again", call4(CALL_TIMERFD_SETTIME, (word)fd, 0, (word)&spec, (word)&old));
    timer_left("old", &old);
    // 掛け直すと、読まれていない数は無くなる。
    arm_timer(fd, 0, 0, 0, 0, 1000000);
    number("readable", readable((int)fd, 1000));
    arm_timer(fd, 0, 0, 0, 100, 0);
    number("cleared", timer_ticks(fd));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void timer_expiries(void) {
    sword fd = new_timer(1, 04000);
    arm_timer(fd, 0, 0, 0, 0, 1000000);
    number("readable", readable((int)fd, 1000));
    number("ticks", timer_ticks(fd));
    show_timer(fd);
    number("again", timer_ticks(fd));
    arm_timer(fd, 0, 0, 20000000, 0, 1000000);
    pause_for(70);
    number("missed", timer_ticks(fd) >= 3);
    pause_for(60);
    // 過ぎた時刻で掛ければすぐ読め、間隔の分はまとめて数える。
    number("past", arm_at(fd, 1, -50, 10000000));
    number("passed", timer_ticks(fd) >= 6);
    arm_timer(fd, 1, 0, 0, 0, 1);
    number("long past", timer_ticks(fd));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    fd = new_timer(0, 04000);
    number("ahead", arm_at(fd, 0, 30, 0));
    number("early", timer_ticks(fd));
    number("readable", readable((int)fd, 1000));
    number("ticks", timer_ticks(fd));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void timer_waits(void) {
    sword fd = new_timer(7, 0);
    arm_timer(fd, 0, 0, 0, 0, 30000000);
    number("waited", timer_ticks(fd));
    // 写したプロセスは同じタイマーを読む。
    arm_timer(fd, 0, 0, 0, 0, 30000000);
    sword child = fork_process();
    if (child == 0) {
        number("child", timer_ticks(fd));
        leave(0);
    }
    reap(child);
    sword watch = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    number("watch", watched((int)watch, 1, (int)fd, 1, 7));
    arm_timer(fd, 0, 0, 30000000, 0, 30000000);
    for (int round = 0; round < 2; round++) {
        harvested("woken", (int)watch, 1, 1000);
        number("ticks", timer_ticks(fd) >= 1);
    }
    call3(CALL_CLOSE, (word)watch, 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void descriptor_timers(void) {
    timer_refusals();
    timer_settings();
    timer_expiries();
    timer_waits();
#ifdef __i386__
    sword fd = new_timer(1, 04000);
    long long spec[4] = {3, 0, 100, 0}, old[4] = {-1, -1, -1, -1};
    number("wide set", call4(CALL_TIMERFD_SETTIME64, (word)fd, 0, (word)spec, 0));
    number("wide get", call3(CALL_TIMERFD_GETTIME64, (word)fd, (word)old, 0));
    number("every", (sword)old[0]);
    number("left", (sword)(old[2] + (old[3] > 0)));
    call3(CALL_CLOSE, (word)fd, 0, 0);
#endif
}
