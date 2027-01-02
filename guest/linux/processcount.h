// 利用者ごとのプロセスの数の上限 (`RLIMIT_NPROC`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_BECOME = 146 };
#elif defined(__x86_64__)
enum { CALL_BECOME = 105 };
#else
enum { CALL_BECOME = 213 };
#endif

enum { LIMIT_PROCESSES = 6 };

// 子を作り、作れなければ理由の番号を書く。
static void spawned(const char *name) {
    sword child = fork_process();
    if (child == 0) leave(0);
    number(name, child < 0 ? child : 0);
    if (child > 0) reap(child);
}

// 上限を 0 にしても、特権のあるプロセスは子を作れる。無ければ作れない (本物と同じ利用者で動かして比べる)。
static void process_counts(void) {
    sword child = fork_process();
    if (child == 0) {
        struct wide_limit before = got_limit(LIMIT_PROCESSES);
        number("none", set_limit(LIMIT_PROCESSES, 0, before.hard));
        spawned("at none");
        number("back", set_limit(LIMIT_PROCESSES, before.hard, before.hard));
        spawned("at hard");
        leave(0);
    }
    reap(child);
}

// 無いファイルを実行する。上限を超えた利用者に替わっていれば、ファイルを探す前に EAGAIN で断る。
static void exec_missing(void) {
    static char *none[] = {0};
    number("exec", call3(CALL_EXECVE, (word)"/missing", (word)none, (word)none));
}

// `uid` の利用者として眠り続ける子を作る。
static sword holder(word uid) {
    int ends[2];
    char byte;
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_BECOME, uid, 0, 0);
        call3(CALL_WRITE, (word)ends[1], (word) "x", 1);
        for (;;) pause_for(1000);
    }
    call3(CALL_READ, (word)ends[0], (word)&byte, 1);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    return child;
}

// 特権のあるプロセスが利用者を替える場面。本物では root で測った。
static void process_counts_as_root(void) {
    sword child = fork_process();
    if (child == 0) {
        set_limit(LIMIT_PROCESSES, 1, 5);
        number("become", call3(CALL_BECOME, 54321, 0, 0));
        spawned("alone at one");
        set_limit(LIMIT_PROCESSES, 0, 5);
        spawned("alone at none");
        leave(0);
    }
    reap(child);

    sword first = holder(54322), second = holder(54322);
    child = fork_process();
    if (child == 0) {
        set_limit(LIMIT_PROCESSES, 1, 5);
        number("become", call3(CALL_BECOME, 54322, 0, 0));
        exec_missing();
        number("raise", set_limit(LIMIT_PROCESSES, 5, 5));
        spawned("raised");
        leave(0);
    }
    reap(child);
    call3(CALL_KILL, (word)first, 9, 0);
    reap(first);
    call3(CALL_KILL, (word)second, 9, 0);
    reap(second);

    child = fork_process();
    if (child == 0) {
        call3(CALL_BECOME, 54323, 0, 0);
        set_limit(LIMIT_PROCESSES, 2, 2);
        sword zombie = fork_process();
        if (zombie == 0) leave(0);
        pause_for(100);
        spawned("beside a zombie");
        reap(zombie);
        spawned("after reaping");
        leave(0);
    }
    reap(child);
}
