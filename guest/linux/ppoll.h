// `ppoll` の場面。process.c が取り込む。

#ifdef __aarch64__
enum { POLL_LONG = CALL_PPOLL };
#else
enum { POLL_LONG = 309, POLL_WIDE = 414 };
#endif

// 時間の二つの欄の幅 `width` (バイト) で `number_` を呼び、答えと書き戻された時間を書く。
static void timed_poll(word number_, int width, const char *name, int fd, long long seconds, long long nanos, word mask_length) {
    static struct { int fd; short events, returned; } watched;
    static union { long long wide[2]; long narrow[2]; } time;
    static unsigned long long mask;
    watched.fd = fd, watched.events = 1, watched.returned = 9;
    if (width == 8) time.wide[0] = seconds, time.wide[1] = nanos;
    else time.narrow[0] = (long)seconds, time.narrow[1] = (long)nanos;
    number(name, call5(number_, (word)&watched, 1, (word)&time, mask_length ? (word)&mask : 0, mask_length));
    number("returned", watched.returned);
    // (100 秒の待ちの残りは、経った時間で替わるので、秒の上の 2 桁だけを見る)
    long long left = width == 8 ? time.wide[0] : time.narrow[0];
    number("seconds", left >= 90 && left <= 100 ? 100 : left);
    if (seconds != 100) number("left nanos", (width == 8 ? time.wide[1] : time.narrow[1]) > 0);
}

static void timed_polls_of(word number_, int width, int ready, int quiet) {
    timed_poll(number_, width, "ready", ready, 0, 0, 0);
    timed_poll(number_, width, "quiet at once", quiet, 0, 0, 0);
    timed_poll(number_, width, "quiet for a while", quiet, 0, 1000000, 0);
    timed_poll(number_, width, "ready with time left", ready, 100, 0, 8);
    timed_poll(number_, width, "negative seconds", ready, -1, 0, 0);
    timed_poll(number_, width, "negative nanos", ready, 0, -1, 0);
    timed_poll(number_, width, "full second of nanos", ready, 0, 1000000000, 0);
    timed_poll(number_, width, "short mask", ready, 0, 0, 4);
    number("unreadable time", call5(number_, 0, 0, 1, 0, 0));
    number("unreadable mask", call5(number_, 0, 0, 0, 1, 8));
    number("unreadable set", call5(number_, 1, 1, 0, 0, 0));
    static struct { int fd; short events, returned; } watched;
    watched.fd = ready, watched.events = 1;
    number("no limit", call5(number_, (word)&watched, 1, 0, 0, 0));
}

static void timed_polls(void) {
    int full[2], empty[2];
    call3(CALL_PIPE, (word)full, 0, 0);
    call3(CALL_PIPE, (word)empty, 0, 0);
    call3(CALL_WRITE, (word)full[1], (word) "x", 1);
    timed_polls_of(POLL_LONG, (int)sizeof(long) == 8 ? 8 : 4, full[0], empty[0]);
#ifndef __aarch64__
    timed_polls_of(POLL_WIDE, 8, full[0], empty[0]);
    // 待っている間のシグナルは EINTR で、残りの時間を書く。
    sword child = fork_process();
    if (child == 0) {
        word action[5] = {(word)queue_caught, 0x10000000 | 0x04000000, (word)queue_restore, 0, 0};
        call4(CALL_SIGACTION, 10, (word)action, 0, 8);
        timed_poll(POLL_WIDE, 8, "interrupted", empty[0], 100, 0, 0);
        leave(0);
    }
    pause_for(50);
    call3(CALL_KILL, (word)child, 10, 0);
    reap(child);
#endif
}
