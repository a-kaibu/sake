// 時刻の名前空間の場面。process.c が setns.h・timerfd.h・uring.h の後に取り込む。時刻は機械と走らせ方で替わるので、ずれを足した
// 分との差が幅に収まるかだけを書く。

#ifdef __aarch64__
enum { CALL_CLOCK_GETTIME = 113, CALL_CLOCK_SLEEP = 115, CALL_TIMER_MAKE = 107, CALL_TIMER_ARM = 110, CALL_TIMER_LEFT = 108 };
#elif defined(__x86_64__)
enum { CALL_CLOCK_GETTIME = 228, CALL_CLOCK_SLEEP = 230, CALL_TIMER_MAKE = 222, CALL_TIMER_ARM = 223, CALL_TIMER_LEFT = 224 };
#else
enum { CALL_CLOCK_GETTIME = 265, CALL_CLOCK_SLEEP = 267, CALL_TIMER_MAKE = 259, CALL_TIMER_ARM = 260, CALL_TIMER_LEFT = 261 };
#endif

enum { SHIFT_MONOTONIC = 1000000, SHIFT_BOOT = 3000000 };

// ホストの読みと見比べる幅 (秒)。場面が走り終わるまでの時間より大きい。
static int timens_near(sword got, sword wanted) { return got >= wanted - 5 && got <= wanted + 120; }

struct timens_time {
    sword seconds, nanos;
};

static struct timens_time timens_now(word clock) {
    struct timens_time now = {-1, -1};
    call3(CALL_CLOCK_GETTIME, clock, (word)&now, 0);
    return now;
}

// `path` の内容を読んで、終わりに 0 を置く。
static const char *timens_text(const char *path) {
    static char room[4096];
    sword fd = userns_open(path, 0);
    sword got = fd < 0 ? 0 : call3(CALL_READ, (word)fd, (word)room, sizeof room - 1);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    room[got < 0 ? 0 : got] = 0;
    return room;
}

static sword timens_number(const char *at) {
    sword value = 0;
    while (*at >= '0' && *at <= '9') value = value * 10 + (*at++ - '0');
    return value;
}

static sword timens_uptime(void) { return timens_number(timens_text("/proc/uptime")); }

static sword timens_booted(void) {
    for (const char *at = timens_text("/proc/stat"); *at; at++) {
        if (at[0] == 'b' && at[1] == 't' && at[2] == 'i' && at[3] == 'm' && at[4] == 'e') return timens_number(at + 6);
    }
    return -1;
}

// `/proc/self/stat` の 22 番目の欄 (始めた時刻の刻み) の秒。
static sword timens_started(void) {
    const char *at = timens_text("/proc/self/stat");
    while (*at && *at != ')') at++;
    for (int spaces = 0; *at && spaces < 20; at++) spaces += *at == ' ';
    return timens_number(at) / 100;
}

static sword timens_sysinfo(void) {
    static sword room[32];
    call3(CALL_SYSINFO, (word)room, 0, 0);
    return room[0];
}

static void timens_link(const char *path, char *out) {
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)out, 63);
    out[got < 0 ? 0 : got] = 0;
}

static void timens_links(const char *title) {
    static char own[64], children[64];
    timens_link("/proc/self/ns/time", own);
    timens_link("/proc/self/ns/time_for_children", children);
    number(title, own[0] == 't' && own[4] == ':' && children[0] == 't' && children[4] == ':');
    number("same as children", same(own, children));
}

static void timens_write(const char *data) { userns_write(data, "/proc/self/timens_offsets", data); }

struct timens_base {
    struct timens_time monotonic, real, boot, raw, coarse;
    sword uptime, booted, started, informed;
};

// (構造体の写しは memcpy を呼ぶので、欄ごとに置く)
static void timens_read(struct timens_base *out) {
    const word clocks[] = {1, 0, 7, 4, 6};
    struct timens_time *const into[] = {&out->monotonic, &out->real, &out->boot, &out->raw, &out->coarse};
    for (word at = 0; at < 5; at++) call3(CALL_CLOCK_GETTIME, clocks[at], (word)into[at], 0);
    out->uptime = timens_uptime();
    out->booted = timens_booted();
    out->started = timens_started();
    out->informed = timens_sysinfo();
}

// `base` からの時計の進みが、`monotonic` と `boot` だけ足した分かを書く。
static void timens_compare(const struct timens_base *base, sword monotonic, sword boot) {
    static struct timens_base now;
    timens_read(&now);
    number("monotonic", timens_near(now.monotonic.seconds - base->monotonic.seconds, monotonic));
    number("raw", timens_near(now.raw.seconds - base->raw.seconds, monotonic));
    number("coarse", timens_near(now.coarse.seconds - base->coarse.seconds, monotonic));
    number("boot", timens_near(now.boot.seconds - base->boot.seconds, boot));
    number("real", timens_near(now.real.seconds - base->real.seconds, 0));
    number("uptime", timens_near(now.uptime - base->uptime, boot));
    number("booted", timens_near(base->booted - now.booted, boot));
    number("sysinfo", timens_near(now.informed - base->informed, boot));
    number("started", timens_near(now.started - base->started, boot));
}

// 時刻を指した待ちは、読む側の時計の時刻で待つ。ずれを引き忘れると、ずれの分だけ長く待つ。
static void timens_sleeps(word clock) {
    struct timens_time before = timens_now(clock), until = before;
    until.seconds += 1;
    number("sleep", call4(CALL_CLOCK_SLEEP, clock, 1, (word)&until, 0));
    number("slept", timens_near(timens_now(clock).seconds - before.seconds, 1));
    until.seconds -= 100;
    number("sleep past", call4(CALL_CLOCK_SLEEP, clock, 1, (word)&until, 0));
}

static void timens_futex(void) {
    static unsigned word_of;
    struct timens_time until = timens_now(1);
    until.seconds += 1;
    // FUTEX_WAIT_BITSET | FUTEX_PRIVATE_FLAG
    number("futex", six(CALL_FUTEX, (word)&word_of, 9 | 128, 0, (word)&until, 0, (word)-1));
    number("woke", timens_near(timens_now(1).seconds - until.seconds, 0));
}

static void timens_timer(word clock) {
    struct timens_time setting[2] = {{0, 0}, {0, 0}}, left[2] = {{-1, 0}, {-1, 0}};
    int id = -1;
    // SIGEV_NONE
    static sword event[16];
    ((int *)event)[sizeof(sword) / 4 + 1] = 1;
    number("timer", call3(CALL_TIMER_MAKE, clock, (word)event, (word)&id));
    setting[1] = timens_now(clock);
    setting[1].seconds += 100;
    number("armed", call4(CALL_TIMER_ARM, (word)id, 1, (word)setting, 0));
    number("left", call3(CALL_TIMER_LEFT, (word)id, (word)left, 0));
    number("about a hundred", left[1].seconds >= 90 && left[1].seconds <= 100);
}

static void timens_descriptor(word clock) {
    struct timens_time setting[2] = {{0, 0}, {0, 0}}, left[2] = {{-1, 0}, {-1, 0}};
    sword fd = call3(CALL_TIMERFD_CREATE, clock, 0, 0);
    setting[1] = timens_now(clock);
    setting[1].seconds += 100;
    number("armed", call4(CALL_TIMERFD_SETTIME, (word)fd, 1, (word)setting, 0));
    number("left", call3(CALL_TIMERFD_GETTIME, (word)fd, (word)left, 0));
    number("about a hundred", left[1].seconds >= 90 && left[1].seconds <= 100);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

// `io_uring` の、時刻を指した時間切れ。`flags` は IORING_TIMEOUT_ABS と時計。
static void timens_ring(word clock, u32 flags) {
    static struct ring_view ring;
    static long long until[2];
    ring_open_view(&ring, 4, 0);
    struct timens_time now = timens_now(clock);
    until[0] = now.seconds + 1;
    until[1] = now.nanos;
    u32 tail = ring_word(&ring, ring.sq[O_TAIL]);
    u32 slot = tail & (ring.sq_entries - 1);
    ring_push(&ring, 11, 0, 0, 0, 7);
    volatile u32 *entry = ring.entries + slot * 16;
    entry[4] = (u32)(word)until;
    entry[6] = 1;
    entry[7] = flags;
    number("entered", ring_enter(ring.fd, 1, 1, RING_GETEVENTS));
    ring_drain(&ring);
    number("expired", timens_near(timens_now(clock).seconds - now.seconds, 1));
    call3(CALL_CLOSE, (word)ring.fd, 0, 0);
}

static void timens_waits(void) {
    timens_sleeps(1);
    timens_sleeps(7);
    timens_futex();
    timens_timer(1);
    timens_timer(7);
    timens_descriptor(1);
    timens_descriptor(7);
}

static void timens_executed(void) {
    timens_links("executed");
    number("shifted", timens_now(1).seconds >= SHIFT_MONOTONIC);
    userns_show("/proc/self/timens_offsets");
}

static void timens_alone(void) {
    userns_show("/proc/self/timens_offsets");
    timens_links("first");
    number("unshare without user", call3(CALL_UNSHARE, NEW_TIME, 0, 0));
    timens_write("monotonic 1 0\n");
}

static void timens_writes(void) {
    static const char *const texts[] = {
        "monotonic 1 0\nboottime 2 0\nmonotonic 9 0\n", "monotonic 3 0 0\n", "monotonic5 6\n", "monotonic +4 0\n", "  monotonic\t7\t8  \n", "monotonic 1 5x\n",
        "monotonic 1.5 0\n", "monotonic 1 0\n\n", "monotonic 1 -0\n", "monotonic 1 +5\n", "1 2 3", "monotonic 1 0\n\nboottime 1 0\n", "monotonic 1 1000000000\n",
        "realtime 1 0\n", "monotonic -999999999 0\n", "boottime 9999999999 0\n", "boottime 5 5\nmonotonic 0 0\n",
    };
    for (word at = 0; at < sizeof texts / sizeof texts[0]; at++) {
        timens_write(texts[at]);
        userns_show("/proc/self/timens_offsets");
    }
    sword fd = userns_open("/proc/self/timens_offsets", 1);
    number("empty", call3(CALL_WRITE, (word)fd, (word) "", 0));
    number("read for writing", call3(CALL_READ, (word)fd, (word) "", 0));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void timens_child(struct timens_base *base, const char *parent_children) {
    static char own[64];
    timens_link("/proc/self/ns/time", own);
    number("entered the children's", same(own, parent_children));
    timens_links("child");
    userns_show("/proc/self/timens_offsets");
    base->started = timens_started() - SHIFT_BOOT;
    timens_compare(base, SHIFT_MONOTONIC, SHIFT_BOOT);
    timens_write("monotonic 1 0\n");
    timens_waits();
    // 二度目の名前空間は、今の子の名前空間のずれを写す。
    number("again", call3(CALL_UNSHARE, NEW_TIME, 0, 0));
    timens_links("again");
    userns_show("/proc/self/timens_offsets");
    timens_write("monotonic 5 0\n");
    userns_show("/proc/self/timens_offsets");
}

static void timens_made(char *const *again) {
    static char own[64], before[64], children[64];
    static struct timens_base base;
    timens_read(&base);
    timens_link("/proc/self/ns/time", before);
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_TIME, 0, 0));
    timens_link("/proc/self/ns/time", own);
    timens_link("/proc/self/ns/time_for_children", children);
    number("stays", same(own, before));
    number("children move", !same(children, before));
    timens_write("monotonic 1000000 0\nboottime 3000000 0\n");
    userns_show("/proc/self/timens_offsets");
    timens_compare(&base, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        timens_child(&base, children);
        leave(0);
    }
    reap(pid);
    timens_write("monotonic 1 0\n");
    // `execve` したプロセスは、子の名前空間に移る。
    pid = fork_process();
    if (pid == 0) {
        static char *words[3];
        words[0] = again[0];
        words[1] = "timens_executed";
        words[2] = 0;
        call3(CALL_EXECVE, (word) "/proc/self/exe", (word)words, (word)(words + 2));
        number("execve", -1);
        leave(1);
    }
    reap(pid);
    // `setns` は、呼んだ側とその子の両方を移す。
    int ready[2] = {-1, -1}, go[2] = {-1, -1};
    char byte = 0;
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    pid = fork_process();
    if (pid == 0) {
        call3(CALL_CLOSE, (word)go[1], 0, 0);
        call3(SYS_write, (word)ready[1], (word)&byte, 1);
        call3(SYS_read, (word)go[0], (word)&byte, 1);
        leave(0);
    }
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    sword held = setns_open(pid, "time");
    sword process = pidfd_open(pid, 0);
    call3(CALL_CLOSE, (word)go[1], 0, 0);
    reap(pid);
    number("join", set_ns(held, NEW_TIME));
    timens_links("joined");
    timens_compare(&base, SHIFT_MONOTONIC, SHIFT_BOOT);
    number("gone", set_ns(process, NEW_TIME));
    call3(CALL_CLOSE, (word)held, 0, 0);
    call3(CALL_CLOSE, (word)process, 0, 0);
}

// `clone3` の子は、頼んだ新しい名前空間にすぐ入る。
static void timens_cloned(void) {
    static unsigned long long arguments[11];
    static char before[64], own[64];
    number("user", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    timens_link("/proc/self/ns/time", before);
    arguments[0] = NEW_TIME;
    arguments[4] = SIGCHLD;
    sword pid = call3(CALL_CLONE3, (word)arguments, sizeof arguments, 0);
    if (pid == 0) {
        timens_link("/proc/self/ns/time", own);
        number("new", !same(own, before));
        timens_links("cloned");
        userns_show("/proc/self/timens_offsets");
        leave(0);
    }
    reap(pid);
    timens_links("parent");
}

// `io_uring` の時刻を指した待ちは、2026 年 5 月より前の Linux が時刻の名前空間のずれを引かないので、本物と並べて走らせる場面とは分ける。
static void timens_ring_scene(void) {
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_TIME, 0, 0));
    timens_write("monotonic 1000000 0\nboottime 3000000 0\n");
    sword pid = fork_process();
    if (pid == 0) {
        timens_ring(1, 1);
        timens_ring(7, 1 | 4);
        leave(0);
    }
    reap(pid);
}

static void timens_scene(char *const *words) {
    sword pid = fork_process();
    if (pid == 0) {
        timens_alone();
        leave(0);
    }
    reap(pid);
    pid = fork_process();
    if (pid == 0) {
        number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_TIME, 0, 0));
        timens_writes();
        leave(0);
    }
    reap(pid);
    pid = fork_process();
    if (pid == 0) {
        timens_made(words);
        leave(0);
    }
    reap(pid);
    pid = fork_process();
    if (pid == 0) {
        timens_cloned();
        leave(0);
    }
    reap(pid);
}
