// 資源の上限を替える場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_PRLIMIT = 261, CALL_SETRLIMIT = 164, CALL_GETRLIMIT = 163 };
#else
enum { CALL_PRLIMIT = 340, CALL_SETRLIMIT = 75, CALL_GETRLIMIT = 191 };
#endif
enum { LIMIT_STACK = 3, LIMIT_CORE = 4, LIMIT_RSS = 5, LIMIT_FILES = 7, LIMIT_LOCKS = 10, NO_LIMIT_KIND = 16 };

struct wide_limit { unsigned long long soft, hard; };

static sword set_limit(word resource, unsigned long long soft, unsigned long long hard) {
    static struct wide_limit wanted;
    wanted.soft = soft, wanted.hard = hard;
    return call4(CALL_PRLIMIT, 0, resource, (word)&wanted, 0);
}

static struct wide_limit got_limit(word resource) {
    static struct wide_limit got;
    call4(CALL_PRLIMIT, 0, resource, 0, (word)&got);
    return got;
}

// 64 KiB の枠を `left` 段重ねて、スタックを下へ伸ばす。
__attribute__((noinline)) static word descend(word left) {
    volatile char frame[65536];
    frame[0] = 1;
    return left ? descend(left - 1) + (word)frame[0] : 0;
}

// 子でスタックの今の上限を `soft` にして、`frames` 段重ねる。
static void deepened(unsigned long long soft, word frames) {
    if (fork_process() == 0) {
        number("stack set", set_limit(LIMIT_STACK, soft, got_limit(LIMIT_STACK).hard));
        number("descended", descend(frames));
        leave(0);
    }
    reap(-1);
}

static void resource_limits(void) {
    static struct wide_limit before, both[2];
    struct wide_limit files = got_limit(LIMIT_FILES);
    number("files", files.soft);
    number("soft above hard", set_limit(LIMIT_FILES, 30, 20));
    number("unknown", set_limit(NO_LIMIT_KIND, 1, 1));
    number("unreadable", call4(CALL_PRLIMIT, 0, LIMIT_FILES, 1, 0));
    number("raise hard", set_limit(LIMIT_FILES, files.soft, files.hard + 1));
    // 古い値は、新しい値を置く前のもの。
    both[1].soft = 16, both[1].hard = files.hard;
    number("lower", call4(CALL_PRLIMIT, 0, LIMIT_FILES, (word)&both[1], (word)&both[0]));
    number("old soft", both[0].soft);
    number("now soft", got_limit(LIMIT_FILES).soft);

    sword last = 0, got;
    while ((got = call3(CALL_DUP, 0, 0, 0)) >= 0) last = got;
    number("full", got);
    number("last", last);
    number("past", call3(CALL_DUP3, 0, 16, 0));
    number("duplicate from past", call3(CALL_FCNTL, 0, 0, 16));
    static struct { int fd; short events, returned; } watched[17];
    for (int i = 0; i < 17; i++) watched[i].fd = -1;
    static long long at_once[2];
    number("too many watched", call5(POLL_LONG, (word)watched, 17, (word)at_once, 0, 0));
    number("as many as allowed", call5(POLL_LONG, (word)watched, 16, (word)at_once, 0, 0));
    // 上限を下げても、開いているものは使える。
    number("lower more", set_limit(LIMIT_FILES, 4, files.hard));
    number("still open", call3(CALL_FCNTL, (word)last, 1, 0));
    number("none free", call3(CALL_DUP, 0, 0, 0));
    for (sword fd = 3; fd <= last; fd++) call3(CALL_CLOSE, (word)fd, 0, 0);
    number("one free", call3(CALL_DUP, 0, 0, 0));
    call3(CALL_CLOSE, 3, 0, 0);

    number("hard down", set_limit(LIMIT_FILES, 8, 32));
    number("hard up again", set_limit(LIMIT_FILES, 8, 33));
    number("soft up to hard", set_limit(LIMIT_FILES, 32, 32));
    if (fork_process() == 0) {
        number("inherited soft", got_limit(LIMIT_FILES).soft);
        number("inherited hard", got_limit(LIMIT_FILES).hard);
        number("child lowers", set_limit(LIMIT_FILES, 5, 6));
        leave(0);
    }
    reap(-1);
    number("kept", got_limit(LIMIT_FILES).soft);

#ifndef __aarch64__
    static unsigned narrow[2];
    narrow[0] = 20, narrow[1] = 30;
    number("narrow set", call3(CALL_SETRLIMIT, LIMIT_FILES, (word)narrow, 0));
    number("narrow get", call3(CALL_GETRLIMIT, LIMIT_FILES, (word)narrow, 0));
    number("narrow soft", narrow[0]);
    number("narrow hard", narrow[1]);
    narrow[0] = 0, narrow[1] = 0xffffffff;
    number("narrow no limit", call3(CALL_SETRLIMIT, LIMIT_CORE, (word)narrow, 0));
    number("core soft", got_limit(LIMIT_CORE).soft);
    number("core hard", got_limit(LIMIT_CORE).hard == ~0ULL);
#else
    static unsigned long long pair[2] = {20, 30};
    number("set", call3(CALL_SETRLIMIT, LIMIT_FILES, (word)pair, 0));
    number("get", call3(CALL_GETRLIMIT, LIMIT_FILES, (word)pair, 0));
    number("set soft", pair[0]);
    number("set hard", pair[1]);
#endif

    before = got_limit(LIMIT_CORE);
    number("no core", set_limit(LIMIT_CORE, 0, before.hard));
    before = got_limit(LIMIT_RSS);
    number("resident", set_limit(LIMIT_RSS, 1 << 20, before.hard));
    number("resident soft", got_limit(LIMIT_RSS).soft);
    number("record locks", set_limit(LIMIT_LOCKS, 10, got_limit(LIMIT_LOCKS).hard));
    before = got_limit(LIMIT_STACK);
    number("same stack", set_limit(LIMIT_STACK, before.soft, before.hard));
    number("stack hard down", set_limit(LIMIT_STACK, before.soft, 1ULL << 30));
    number("stack hard", got_limit(LIMIT_STACK).hard);
    // 上げた上限まで伸び、下げた上限の先はシグナルになる。
    deepened(64ULL << 20, 512);
    deepened(1ULL << 20, 64);
}
