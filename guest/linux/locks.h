// ファイルの鍵 (`flock`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_FLOCK = 32 };
#elif defined(__x86_64__)
enum { CALL_FLOCK = 73 };
#else
enum { CALL_FLOCK = 143 };
#endif
enum { SHARED_LOCK = 1, EXCLUSIVE_LOCK = 2, AT_ONCE = 4, UNLOCK = 8 };

static sword flock_on(sword fd, word operation) { return call3(CALL_FLOCK, (word)fd, operation, 0); }

static sword opened_at(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, flags, 0600); }

// 子が取った鍵を親が待つ。子が終わって記述子が閉じれば、取れる。
static void lock_waits(const char *path) {
    int ready[2], asked[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)asked, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        sword fd = opened_at(path, 2);
        flock_on(fd, EXCLUSIVE_LOCK);
        call3(CALL_WRITE, (word)ready[1], (word) "x", 1);
        // 親が busy を書いてから続ける (順番を回すだけでは、どちらが先に書くかが本物の Linux で決まらない)。
        char heard;
        call3(CALL_READ, (word)asked[0], (word)&heard, 1);
        for (int i = 0; i < 100; i++) call3(CALL_YIELD, 0, 0, 0);
        number("child holds still", flock_on(fd, EXCLUSIVE_LOCK | AT_ONCE));
        leave(0);
    }
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    sword fd = opened_at(path, 0);
    number("busy", flock_on(fd, SHARED_LOCK | AT_ONCE));
    call3(CALL_WRITE, (word)asked[1], (word) "x", 1);
    number("waited", flock_on(fd, SHARED_LOCK));
    reap(child);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
    call3(CALL_CLOSE, (word)asked[0], 0, 0);
    call3(CALL_CLOSE, (word)asked[1], 0, 0);
}

#ifndef __aarch64__
// `caught` で SIGUSR1 を関数 (SA_RESTART なし) で受けるようにしてから、`ready` で知らせる。
static void catch_interrupts(int ready) {
    word action[5] = {(word)queue_caught, 0x04000000, (word)queue_restore, 0, 0};
    call4(CALL_SIGACTION, 10, (word)action, 0, 8);
    call3(CALL_WRITE, (word)ready, (word) "x", 1);
}

// 子の待ちが中断されて終わるまで、シグナルを送り続ける。待ち始める前に届いたシグナルは、何もせずに返る。
static void interrupt_until_done(sword child, const int *ready) {
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    int status = 0;
    do {
        pause_for(20);
        call3(CALL_KILL, (word)child, 10, 0);
    } while (call5(CALL_WAIT4, (word)child, (word)&status, 1, 0, 0) != child);
    number("status", status);
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
}

// 待っている間にシグナルを受けると、SA_RESTART が無ければ EINTR。
static void lock_interrupted(const char *path) {
    sword held = opened_at(path, 0);
    flock_on(held, EXCLUSIVE_LOCK);
    int ready[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        catch_interrupts(ready[1]);
        number("interrupted", flock_on(opened_at(path, 0), SHARED_LOCK));
        leave(0);
    }
    interrupt_until_done(child, ready);
    call3(CALL_CLOSE, (word)held, 0, 0);
}
#endif

static void file_locks(void) {
    static char path[] = "locked-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof path - 2; own; at--, own /= 10) path[at] = (char)('0' + own % 10);
    call3(CALL_CLOSE, (word)opened_at(path, 0101), 0, 0);
    sword first = opened_at(path, 0), second = opened_at(path, 1), copy = call3(CALL_DUP, (word)first, 0, 0);
    number("closed descriptor", flock_on(99, SHARED_LOCK));
    number("closed descriptor nothing", flock_on(99, 0));
    number("nothing", flock_on(first, 0));
    number("both", flock_on(first, SHARED_LOCK | EXCLUSIVE_LOCK));
    number("at once only", flock_on(first, AT_ONCE));
    number("unknown bit", flock_on(first, SHARED_LOCK | 16));
    number("mandatory", flock_on(first, 32 | SHARED_LOCK));
    number("path only", flock_on(opened_at(path, PATH_ONLY), SHARED_LOCK));
    number("path only unlock", flock_on(opened_at(path, PATH_ONLY), UNLOCK));
    number("unheld unlock", flock_on(first, UNLOCK));
    number("first shared", flock_on(first, SHARED_LOCK));
    number("second shared", flock_on(second, SHARED_LOCK));
    number("copy converts", flock_on(copy, EXCLUSIVE_LOCK | AT_ONCE));
    number("second exclusive", flock_on(second, EXCLUSIVE_LOCK | AT_ONCE));
    number("first after failed", flock_on(first, EXCLUSIVE_LOCK | AT_ONCE));
    number("again", flock_on(first, EXCLUSIVE_LOCK | AT_ONCE));
    number("other refused", flock_on(second, SHARED_LOCK | AT_ONCE));
    number("downgrade", flock_on(copy, SHARED_LOCK | AT_ONCE));
    number("other allowed", flock_on(second, SHARED_LOCK | AT_ONCE));
    call3(CALL_CLOSE, (word)second, 0, 0);
    call3(CALL_CLOSE, (word)first, 0, 0);
    sword third = opened_at(path, 0);
    number("copy keeps", flock_on(third, EXCLUSIVE_LOCK | AT_ONCE));
    call3(CALL_CLOSE, (word)copy, 0, 0);
    number("released", flock_on(third, EXCLUSIVE_LOCK | AT_ONCE));
    if (fork_process() == 0) {
        number("child shares", flock_on(third, UNLOCK));
        leave(0);
    }
    call3(CALL_YIELD, 0, 0, 0);
    reap(-1);
    sword fourth = opened_at(path, 0);
    number("after child", flock_on(fourth, EXCLUSIVE_LOCK | AT_ONCE));
    call3(CALL_CLOSE, (word)fourth, 0, 0);
    call3(CALL_CLOSE, (word)third, 0, 0);

    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("pipe", flock_on(ends[0], EXCLUSIVE_LOCK | AT_ONCE));
    number("pipe other end", flock_on(ends[1], EXCLUSIVE_LOCK | AT_ONCE));
    sword null = opened_at("/dev/null", 2), null_again = opened_at("/dev/null", 2);
    number("device", flock_on(null, EXCLUSIVE_LOCK | AT_ONCE));
    number("device again", flock_on(null_again, EXCLUSIVE_LOCK | AT_ONCE));
    sword counter = call3(CALL_EVENTFD, 0, 0, 0), counter_again = call3(CALL_EVENTFD, 0, 0, 0);
    number("counter", flock_on(counter, EXCLUSIVE_LOCK | AT_ONCE));
    number("another counter", flock_on(counter_again, EXCLUSIVE_LOCK | AT_ONCE));
    sword socket = call3(CALL_SOCKET, 1, 1, 0), socket_again = call3(CALL_SOCKET, 1, 1, 0);
    number("socket", flock_on(socket, EXCLUSIVE_LOCK | AT_ONCE));
    number("another socket", flock_on(socket_again, EXCLUSIVE_LOCK | AT_ONCE));
    sword directory = opened_at(".", 0);
    number("directory", flock_on(directory, SHARED_LOCK | AT_ONCE));

    lock_waits(path);
#ifndef __aarch64__
    lock_interrupted(path);
#endif
    number("removed", call3(CALL_UNLINKAT, (word)-100, (word)path, 0));
}

// 範囲の鍵 (fcntl)。欄は struct flock (arm64) と struct flock64 (i386) の並び。
#ifdef __aarch64__
enum { ASK_LOCK = 5, TRY_LOCK = 6, WAIT_LOCK = 7, OPEN_ASK = 36, OPEN_TRY = 37, OPEN_WAIT = 38 };
#elif defined(__x86_64__)
enum { ASK_LOCK = 5, TRY_LOCK = 6, WAIT_LOCK = 7, OPEN_ASK = 36, OPEN_TRY = 37, OPEN_WAIT = 38 };
#else
enum { ASK_LOCK = 12, TRY_LOCK = 13, WAIT_LOCK = 14, OPEN_ASK = 36, OPEN_TRY = 37, OPEN_WAIT = 38 };
#endif
enum { READ_LOCK = 0, WRITE_LOCK = 1, NO_LOCK = 2 };
struct range_lock { short type, whence; long long start, length; int pid; } __attribute__((aligned(4)));

#ifndef __i386__
#define CALL_RECORD CALL_FCNTL
#else
enum { CALL_RECORD = 221 };
#endif

static sword record(sword fd, word command, short type, short whence, long long start, long long length) {
    static struct range_lock lock;
    lock = (struct range_lock){type, whence, start, length, 0};
    return call3(CALL_RECORD, (word)fd, command, (word)&lock);
}

// 他の持ち主 (開いたものの鍵) から見た、`start` から `length` の書く鍵とぶつかる鍵。
static void seen(const char *name, sword fd, word command, short type, long long start, long long length) {
    static struct range_lock lock;
    lock = (struct range_lock){type, 0, start, length, 0};
    number(name, call3(CALL_RECORD, (word)fd, command, (word)&lock));
    number("type", lock.type);
    number("whence", lock.whence);
    number("start", lock.start);
    number("length", lock.length);
    number("pid", lock.pid > 0 ? lock.pid == call3(CALL_GETPID, 0, 0, 0) ? 2 : 1 : lock.pid);
}

static void record_arguments(const char *path) {
    sword both = opened_at(path, 2), only_read = opened_at(path, 0), only_write = opened_at(path, 1), path_only = opened_at(path, PATH_ONLY);
    number("closed", record(99, TRY_LOCK, READ_LOCK, 0, 0, 0));
    number("path only", record(path_only, TRY_LOCK, READ_LOCK, 0, 0, 0));
    number("nowhere", call3(CALL_RECORD, (word)both, TRY_LOCK, 1));
    number("ask nowhere", call3(CALL_RECORD, (word)both, ASK_LOCK, 1));
    number("type", record(both, TRY_LOCK, 3, 0, 0, 0));
    number("negative type", record(both, TRY_LOCK, -1, 0, 0, 0));
    number("whence", record(both, TRY_LOCK, READ_LOCK, 3, 0, 0));
    number("before start", record(both, TRY_LOCK, READ_LOCK, 0, -1, 0));
    number("length before start", record(both, TRY_LOCK, READ_LOCK, 0, 5, -6));
    number("length back", record(both, TRY_LOCK, READ_LOCK, 0, 5, -5));
    number("overflow", record(both, TRY_LOCK, READ_LOCK, 0, 0x7fffffffffffffffLL, 2));
    number("last byte", record(both, TRY_LOCK, READ_LOCK, 0, 0x7fffffffffffffffLL, 1));
    number("read on write only", record(only_write, TRY_LOCK, READ_LOCK, 0, 0, 1));
    number("write on read only", record(only_read, TRY_LOCK, WRITE_LOCK, 0, 0, 1));
    number("unlock on read only", record(only_read, TRY_LOCK, NO_LOCK, 0, 0, 1));
    number("ask write on read only", record(only_read, ASK_LOCK, WRITE_LOCK, 0, 0, 1));
    number("ask unlock", record(both, ASK_LOCK, NO_LOCK, 0, 0, 1));
    number("open ask unlock", record(both, OPEN_ASK, NO_LOCK, 0, 0, 1));
    static struct range_lock lock;
    lock = (struct range_lock){READ_LOCK, 0, 0, 0, 5};
    number("open with pid", call3(CALL_RECORD, (word)both, OPEN_TRY, (word)&lock));
    number("open ask with pid", call3(CALL_RECORD, (word)both, OPEN_ASK, (word)&lock));
    number("process with pid", call3(CALL_RECORD, (word)both, TRY_LOCK, (word)&lock));
#ifdef __i386__
    static struct { short type, whence; int start, length, pid; } narrow;
    narrow.type = WRITE_LOCK, narrow.whence = 0, narrow.start = 0, narrow.length = 1;
    number("narrow", call3(CALL_FCNTL, (word)both, 6, (word)&narrow));
    // 32 ビットの欄に入らない位置の鍵を聞くと EOVERFLOW、長さは欄の上限まで。
    number("far", record(both, TRY_LOCK, NO_LOCK, 0, 0, 0));
    number("far lock", record(both, OPEN_TRY, WRITE_LOCK, 0, 1LL << 40, 1));
    narrow.type = WRITE_LOCK, narrow.whence = 0, narrow.start = 0, narrow.length = 0;
    number("narrow ask far", call3(CALL_FCNTL, (word)both, 5, (word)&narrow));
    number("narrow type", narrow.type);
    record(both, OPEN_TRY, NO_LOCK, 0, 0, 0);
    number("long lock", record(both, OPEN_TRY, WRITE_LOCK, 0, 0, 1LL << 40));
    narrow.type = WRITE_LOCK, narrow.whence = 0, narrow.start = 0, narrow.length = 0;
    number("narrow ask long", call3(CALL_FCNTL, (word)both, 5, (word)&narrow));
    number("narrow type", narrow.type);
    number("narrow length", narrow.length);
#endif
    call3(CALL_CLOSE, (word)path_only, 0, 0);
    call3(CALL_CLOSE, (word)only_write, 0, 0);
    call3(CALL_CLOSE, (word)only_read, 0, 0);
    call3(CALL_CLOSE, (word)both, 0, 0);
}

// 同じ持ち主の鍵は、分かれ、まとまる。別に開いたものの鍵として覗く。
static void record_ranges(const char *path) {
    sword own = opened_at(path, 2), probe = opened_at(path, 2);
    number("first", record(own, TRY_LOCK, WRITE_LOCK, 0, 10, 10));
    number("touching", record(own, TRY_LOCK, WRITE_LOCK, 0, 20, 10));
    seen("merged", probe, OPEN_ASK, WRITE_LOCK, 25, 1);
    number("hole", record(own, TRY_LOCK, NO_LOCK, 0, 15, 2));
    seen("left part", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    seen("right part", probe, OPEN_ASK, WRITE_LOCK, 16, 0);
    number("middle read", record(own, TRY_LOCK, READ_LOCK, 0, 12, 10));
    seen("before the read", probe, OPEN_ASK, WRITE_LOCK, 0, 12);
    seen("read part", probe, OPEN_ASK, READ_LOCK, 12, 0);
    seen("after the read", probe, OPEN_ASK, WRITE_LOCK, 22, 0);
    number("all", record(own, TRY_LOCK, NO_LOCK, 0, 0, 0));
    seen("nothing", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    call3(CALL_WRITE, (word)own, (word) "0123456789", 10);
    number("from here", record(own, TRY_LOCK, WRITE_LOCK, 1, -4, 2));
    seen("here", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    number("from end", record(own, TRY_LOCK, WRITE_LOCK, 2, 5, 0));
    seen("end", probe, OPEN_ASK, WRITE_LOCK, 9, 0);
    // 別に開いたものを閉じると、プロセスの鍵は全て消える。
    number("flock beside", flock_on(probe, EXCLUSIVE_LOCK | AT_ONCE));
    call3(CALL_CLOSE, (word)opened_at(path, 0), 0, 0);
    seen("closed another", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    number("open lock", record(own, OPEN_TRY, WRITE_LOCK, 0, 0, 4));
    number("process lock over open", record(own, TRY_LOCK, WRITE_LOCK, 0, 0, 1));
    seen("open owner", own, ASK_LOCK, READ_LOCK, 0, 0);
    seen("same description", own, OPEN_ASK, WRITE_LOCK, 0, 0);
    seen("own locks", own, OPEN_ASK, NO_LOCK, 0, 0);
    call3(CALL_CLOSE, (word)opened_at(path, 0), 0, 0);
    seen("open survives", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    sword copy = call3(CALL_DUP, (word)own, 0, 0);
    call3(CALL_CLOSE, (word)own, 0, 0);
    seen("copy holds", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    call3(CALL_CLOSE, (word)copy, 0, 0);
    seen("released", probe, OPEN_ASK, WRITE_LOCK, 0, 0);
    call3(CALL_CLOSE, (word)probe, 0, 0);
}

static void record_processes(const char *path) {
    sword fd = opened_at(path, 2);
    number("parent", record(fd, TRY_LOCK, WRITE_LOCK, 0, 0, 4));
    if (fork_process() == 0) {
        number("child read", record(fd, TRY_LOCK, READ_LOCK, 0, 0, 1));
        seen("child sees", fd, ASK_LOCK, READ_LOCK, 0, 0);
        number("child unlock", record(fd, TRY_LOCK, NO_LOCK, 0, 0, 0));
        number("child other", record(fd, TRY_LOCK, WRITE_LOCK, 0, 4, 4));
        leave(0);
    }
    reap(-1);
    seen("after child", fd, OPEN_ASK, WRITE_LOCK, 4, 4);
    record(fd, TRY_LOCK, NO_LOCK, 0, 0, 0);

    int ready[2], done[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)done, 0, 0);
    char byte;
    sword child = fork_process();
    if (child == 0) {
        record(fd, TRY_LOCK, WRITE_LOCK, 0, 0, 1);
        call3(CALL_WRITE, (word)ready[1], (word) "x", 1);
        call3(CALL_READ, (word)done[0], (word)&byte, 1);
        // 親が 1 を持ち 0 を待つので、1 を待つと行き詰まる。
        for (int i = 0; i < 100; i++) call3(CALL_YIELD, 0, 0, 0);
        number("deadlock", record(fd, WAIT_LOCK, WRITE_LOCK, 0, 1, 1));
        leave(0);
    }
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    number("second byte", record(fd, TRY_LOCK, WRITE_LOCK, 0, 1, 1));
    number("busy", record(fd, TRY_LOCK, READ_LOCK, 0, 0, 1));
    call3(CALL_WRITE, (word)done[1], (word) "x", 1);
    number("waited", record(fd, WAIT_LOCK, WRITE_LOCK, 0, 0, 1));
    reap(child);
    record(fd, TRY_LOCK, NO_LOCK, 0, 0, 0);
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
    call3(CALL_CLOSE, (word)done[0], 0, 0);
    call3(CALL_CLOSE, (word)done[1], 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

#ifndef __aarch64__
static void record_interrupted(const char *path) {
    sword held = opened_at(path, 2);
    record(held, TRY_LOCK, WRITE_LOCK, 0, 0, 1);
    int ready[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        catch_interrupts(ready[1]);
        number("interrupted", record(held, WAIT_LOCK, WRITE_LOCK, 0, 0, 1));
        leave(0);
    }
    interrupt_until_done(child, ready);
    call3(CALL_CLOSE, (word)held, 0, 0);
}
#endif

static void record_locks(void) {
    static char path[] = "ranged-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof path - 2; own; at--, own /= 10) path[at] = (char)('0' + own % 10);
    call3(CALL_CLOSE, (word)opened_at(path, 0101), 0, 0);
    record_arguments(path);
    record_ranges(path);
    record_processes(path);
#ifndef __aarch64__
    record_interrupted(path);
#endif
    number("removed", call3(CALL_UNLINKAT, (word)-100, (word)path, 0));
}
