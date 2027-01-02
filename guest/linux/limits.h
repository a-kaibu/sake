// 資源の上限を替える場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_PRLIMIT = 261, CALL_SETRLIMIT = 164, CALL_GETRLIMIT = 163 };
#elif defined(__x86_64__)
enum { CALL_PRLIMIT = 302, CALL_SETRLIMIT = 160, CALL_GETRLIMIT = 97 };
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

#ifdef __aarch64__
enum { CALL_MLOCK = 228, CALL_MUNLOCK = 229, CALL_MUNLOCKALL = 231, CALL_MLOCK2 = 284, CALL_SETRESUID = 147 };
#elif defined(__x86_64__)
enum { CALL_MLOCK = 149, CALL_MUNLOCK = 150, CALL_MUNLOCKALL = 152, CALL_MLOCK2 = 325, CALL_SETRESUID = 117 };
#else
enum { CALL_MLOCK = 150, CALL_MUNLOCK = 151, CALL_MUNLOCKALL = 153, CALL_MLOCK2 = 376, CALL_SETRESUID = 208 };
#endif
enum { LIMIT_LOCKED_MEMORY = 8, DISCARD = 4, INVALIDATE = 2, MAY_MOVE_MAPPING = 1 };

static sword six(word number, word a, word b, word c, word d, word e, word f);

// 固定した所は `msync` の `MS_INVALIDATE` が EBUSY になるので、印の付いたページが分かる。
static void shown_locks(word at, word pages) {
    for (word page = 0; page < pages; page++) number("held", call3(CALL_MSYNC, at + page * 4096, 4096, INVALIDATE));
}

// 特権の無い子で、固定してよい量を 64 KiB にして固定する。
#include "scheduling.h"

static void memory_locks(void) {
    if (fork_process() == 0) {
        if (call3(CALL_GETUID, 0, 0, 0) == 0) number("leave root", call3(CALL_SETRESUID, 65534, 65534, 65534));
        number("limit", set_limit(LIMIT_LOCKED_MEMORY, 65536, 65536));
        word at = (word)six(CALL_MMAP, 0, 32 * 4096, 3, 0x22, (word)-1, 0);
        number("one byte", call3(CALL_MLOCK, at + 4097, 1, 0));
        shown_locks(at, 3);
        number("again", call3(CALL_MLOCK, at, 15 * 4096, 0));
        number("over", call3(CALL_MLOCK, at + 16 * 4096, 2 * 4096, 0));
        number("last", call3(CALL_MLOCK, at + 16 * 4096, 4096, 0));
        number("discard held", call3(CALL_MADVISE, at, 4096, DISCARD));
        number("unlock", call3(CALL_MUNLOCK, at, 4096, 0));
        number("discard", call3(CALL_MADVISE, at, 4096, DISCARD));
        number("bad flag", call3(CALL_MLOCK2, at, 4096, 2));
        number("on fault", call3(CALL_MLOCK2, at, 4096, 1));
        shown_locks(at, 1);
        call3(CALL_MUNMAP, at + 2 * 4096, 4096, 0);
        number("unlock hole", call3(CALL_MUNLOCK, at, 4 * 4096, 0));
        shown_locks(at, 2);
        number("lock hole", call3(CALL_MLOCK, at, 4 * 4096, 0));
        shown_locks(at, 2);
        number("unlock all", call3(CALL_MUNLOCKALL, 0, 0, 0));
        shown_locks(at, 2);
        word closed = (word)six(CALL_MMAP, 0, 8192, 0, 0x22, (word)-1, 0);
        number("closed", call3(CALL_MLOCK, closed, 8192, 0));
        number("closed unlock", call3(CALL_MUNLOCK, closed, 8192, 0));
        number("nothing", call3(CALL_MLOCK, at, 0, 0));
        number("wrap", call3(CALL_MLOCK, (word)-4096, 8192, 0));
        word grown = (word)six(CALL_MMAP, 0, 4096, 3, 0x22, (word)-1, 0);
        number("small", call3(CALL_MLOCK, grown, 4096, 0));
        number("grow over", six(CALL_MREMAP, grown, 4096, 32 * 4096, MAY_MOVE_MAPPING, 0, 0));
        word moved = (word)six(CALL_MREMAP, grown, 4096, 8192, MAY_MOVE_MAPPING, 0, 0);
        shown_locks(moved, 2);
        if (fork_process() == 0) {
            shown_locks(moved, 2);
            leave(0);
        }
        reap(-1);
        number("no allowance", set_limit(LIMIT_LOCKED_MEMORY, 0, 65536));
        number("refused", call3(CALL_MLOCK, moved, 4096, 0));
        number("still unlocks", call3(CALL_MUNLOCK, moved, 8192, 0));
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

#ifdef __i386__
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
    memory_locks();
    scheduling_policies();
}

// スタックの上限を替える場面。

static sword six(word number, word a, word b, word c, word d, word e, word f);

// `depth` 枚のページ分だけ、スタックを深くする。下の段が上の段の内容を読むので、段ごとに別のページになる。
static __attribute__((noinline)) word dig_below(word depth, volatile unsigned char *above) {
    volatile unsigned char page[4096];
    page[0] = (unsigned char)(*above + 1);
    if (!depth) return page[0];
    word below = dig_below(depth - 1, page);
    return below + page[0] - page[0];
}

static word dig(word depth) {
    volatile unsigned char top = 0;
    return dig_below(depth, &top);
}

// `placed` の場面を、今の上限で実行する。
static void run_placed(void) {
    static const char *arguments[] = {"process", "placed", 0};
    static const char *handed[] = {0};
    number("failed", call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)handed));
}

// 実行した先で、上限と、新しい対応づけの番地を書く。
static void placed(void) {
    number("placed soft", got_limit(LIMIT_STACK).soft);
    sword at = six(CALL_MMAP, 0, 4096, 3, 0x22, (word)-1, 0);
    number("mapped near", (word)at >> 20);
    number("dug", dig(64));
}

// 上限を `soft` にした子で `placed` を実行する。
static void placed_under(unsigned long long soft) {
    unsigned long long hard = got_limit(LIMIT_STACK).hard;
    if (fork_process() == 0) {
        number("set", set_limit(LIMIT_STACK, soft, hard));
        run_placed();
        leave(1);
    }
    reap(-1);
}

// `bytes` 本の 100000 バイトの引数を渡して実行した答え。実行できれば、その先は `placed` を書かずに終わる。
static void argued(const char *name, unsigned long long soft, int count) {
    static char long_text[100000];
    static const char *arguments[40];
    static const char *handed[] = {0};
    unsigned long long hard = got_limit(LIMIT_STACK).hard;
    for (int i = 0; i < 99999; i++) long_text[i] = 'x';
    if (fork_process() == 0) {
        set_limit(LIMIT_STACK, soft, hard);
        arguments[0] = "process", arguments[1] = "quiet";
        for (int i = 0; i < count; i++) arguments[2 + i] = long_text;
        arguments[2 + count] = 0;
        number(name, call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)handed));
        leave(1);
    }
    reap(-1);
}

static void stack_limit(void) {
    struct wide_limit before = got_limit(LIMIT_STACK);
    number("soft", before.soft);
    if (fork_process() == 0) {
        number("past default", dig(4096));
        leave(0);
    }
    reap(-1);
    number("raise", set_limit(LIMIT_STACK, 64 << 20, before.hard));
    number("raised", got_limit(LIMIT_STACK).soft);
    if (fork_process() == 0) {
        number("deep", dig(4096));
        leave(0);
    }
    reap(-1);
    if (fork_process() == 0) {
        number("lower", set_limit(LIMIT_STACK, 1 << 20, before.hard));
        number("within", dig(128));
        number("beyond", dig(512));
        leave(0);
    }
    reap(-1);
    placed_under(1 << 20);
    placed_under(200 << 20);
    placed_under(1ULL << 30);
    placed_under(~0ULL);
    argued("arguments past default", before.soft, 31);
    argued("arguments under raised", 16 << 20, 31);
    argued("arguments past quarter", 16 << 20, 39);
    argued("arguments past small", 1 << 16, 1);
    number("kept", got_limit(LIMIT_STACK).soft);
}
