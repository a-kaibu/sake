// ファイルの鍵 (`flock`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_FLOCK = 32 };
#else
enum { CALL_FLOCK = 143 };
#endif
enum { SHARED_LOCK = 1, EXCLUSIVE_LOCK = 2, AT_ONCE = 4, UNLOCK = 8 };

static sword flock_on(sword fd, word operation) { return call3(CALL_FLOCK, (word)fd, operation, 0); }

static sword opened_at(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, flags, 0600); }

// 子が取った鍵を親が待つ。子が終わって記述子が閉じれば、取れる。
static void lock_waits(const char *path) {
    int ready[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        sword fd = opened_at(path, 2);
        flock_on(fd, EXCLUSIVE_LOCK);
        call3(CALL_WRITE, (word)ready[1], (word) "x", 1);
        for (int i = 0; i < 100; i++) call3(CALL_YIELD, 0, 0, 0);
        number("child holds still", flock_on(fd, EXCLUSIVE_LOCK | AT_ONCE));
        leave(0);
    }
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    sword fd = opened_at(path, 0);
    number("busy", flock_on(fd, SHARED_LOCK | AT_ONCE));
    number("waited", flock_on(fd, SHARED_LOCK));
    reap(child);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
}

#ifndef __aarch64__
// 待っている間にシグナルを受けると、SA_RESTART が無ければ EINTR。
static void lock_interrupted(const char *path) {
    sword held = opened_at(path, 0);
    flock_on(held, EXCLUSIVE_LOCK);
    sword child = fork_process();
    if (child == 0) {
        word action[5] = {(word)queue_caught, 0x04000000, (word)queue_restore, 0, 0};
        call4(CALL_SIGACTION, 10, (word)action, 0, 8);
        number("interrupted", flock_on(opened_at(path, 0), SHARED_LOCK));
        leave(0);
    }
    pause_for(50);
    call3(CALL_KILL, (word)child, 10, 0);
    reap(child);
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
