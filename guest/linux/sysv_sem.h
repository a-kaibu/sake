// System V のセマフォの場面。sysv.h の後に process.c が取り込む。

#ifdef __aarch64__
enum { CALL_SEMGET = 190, CALL_SEMCTL = 191, CALL_SEMTIMEDOP = 192 };
#elif defined(__x86_64__)
enum { CALL_SEMGET = 64, CALL_SEMCTL = 66, CALL_SEMTIMEDOP = 220 };
#else
enum { CALL_SEMGET = 393, CALL_SEMCTL = 394, CALL_SEMTIMEDOP = 420 };
#endif

enum { SEMAPHORE_PID = 11, SEMAPHORE_VALUE = 12, SEMAPHORE_ALL = 13, SEMAPHORE_WAITING = 14, SEMAPHORE_ZERO = 15, SEMAPHORE_SET_VALUE = 16, SEMAPHORE_SET_ALL = 17, SEMAPHORE_STATE_PLACE = 18, SEMAPHORE_LIMITS = 19, SEMAPHORE_ANY = 20, SEMAPHORE_UNDO = 010000 };

// semid64_ds。
struct set_state {
    unsigned int key, user, group, creator, creator_group;
#ifdef __aarch64__
    unsigned int mode;
    unsigned short sequence, padding;
    unsigned long long unused[2];
    unsigned long long operated, changed, semaphores, unused_tail[2];
#elif defined(__x86_64__)
    // x86 の semid64_ds は、時刻の後にそれぞれ予備の欄がある。
    unsigned int mode;
    unsigned short sequence, padding;
    unsigned long long unused[2];
    unsigned long long operated, operated_unused, changed, changed_unused, semaphores, unused_tail[2];
#else
    unsigned short mode, padding, sequence, padding2;
    unsigned int unused[2];
    unsigned int operated, operated_high, changed, changed_high, semaphores, unused_tail[2];
#endif
};

struct operation { unsigned short number; short change, flags; };

static sword set_of(int key, int count, int flags) { return call3(CALL_SEMGET, (word)key, (word)count, (word)flags); }

static sword set_control(sword set, int number, int command, word argument) { return call4(CALL_SEMCTL, (word)set, (word)number, (word)command, argument); }

// 時間の限り (ミリ秒、負なら限りなし) を付けた semop。
static sword operate_within(sword set, struct operation *operations, word count, long milliseconds) {
    long long time[2] = {milliseconds / 1000, milliseconds % 1000 * 1000000};
    return call4(CALL_SEMTIMEDOP, (word)set, (word)operations, count, milliseconds < 0 ? 0 : (word)time);
}

static sword operate_one(sword set, int which, int change, int flags) {
    struct operation operation = {(unsigned short)which, (short)change, (short)flags};
    return operate_within(set, &operation, 1, -1);
}

static void values_of(const char *name, sword set, int count) {
    static unsigned short values[8];
    number(name, set_control(set, 0, SEMAPHORE_ALL, (word)values));
    for (int at = 0; at < count; at++) number("value", values[at]);
}

static void set_report(sword set) {
    static struct set_state state;
    number("stat", set_control(set, 0, IPC_STATE, (word)&state));
    number("mode", state.mode);
    number("owner", state.user == own_user() && state.creator == own_user() && state.group == own_group());
    number("semaphores", (sword)state.semaphores);
    number("operated", state.operated != 0);
    number("changed", state.changed != 0);
}

static void set_names(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    int key = 0x5b000000 | (int)self;
    number("absent", set_of(key, 2, 0600));
    number("no count", set_of(key, 0, IPC_CREATE | 0600));
    number("too many", set_of(key, 32001, IPC_CREATE | 0600));
    number("negative", set_of(key, -1, IPC_CREATE | 0600));
    sword set = set_of(key, 3, IPC_CREATE | 0600);
    number("made", set >= 0);
    number("same", set_of(key, 0, 0) == set);
    number("fewer", set_of(key, 2, 0) == set);
    number("more", set_of(key, 4, 0));
    number("exclusive", set_of(key, 3, IPC_CREATE | IPC_EXCLUSIVE | 0600));
    set_report(set);
    values_of("all", set, 3);
    number("removed", set_control(set, 0, IPC_REMOVE, 0));
    number("removed again", set_control(set, 0, IPC_REMOVE, 0));
    number("gone", operate_one(set, 0, 1, 0));
    sword closed = set_of(0, 1, 0);
    number("closed value", set_control(closed, 0, SEMAPHORE_VALUE, 0));
    number("closed set", set_control(closed, 0, SEMAPHORE_SET_VALUE, 1));
    number("closed operate", operate_one(closed, 0, 1, 0));
    number("closed wait zero", operate_one(closed, 0, 0, IPC_DONT_WAIT));
    number("closed removed", set_control(closed, 0, IPC_REMOVE, 0));
}

static void set_values(void) {
    sword self = call3(CALL_GETPID, 0, 0, 0);
    sword set = set_of(0, 3, 0600);
    number("value", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("pid before", set_control(set, 0, SEMAPHORE_PID, 0));
    number("past value", set_control(set, 3, SEMAPHORE_VALUE, 0));
    number("negative number", set_control(set, -1, SEMAPHORE_VALUE, 0));
    number("set", set_control(set, 1, SEMAPHORE_SET_VALUE, 5));
    number("too large", set_control(set, 1, SEMAPHORE_SET_VALUE, 32768));
    number("below", set_control(set, 1, SEMAPHORE_SET_VALUE, (word)-1));
    number("largest", set_control(set, 2, SEMAPHORE_SET_VALUE, 32767));
    number("pid after", set_control(set, 1, SEMAPHORE_PID, 0) == self);
    values_of("all", set, 3);
    static unsigned short values[3] = {7, 40000, 0};
    number("set all too large", set_control(set, 0, SEMAPHORE_SET_ALL, (word)values));
    values[1] = 2;
    number("set all", set_control(set, 0, SEMAPHORE_SET_ALL, (word)values));
    values_of("all", set, 3);
    number("set all nowhere", set_control(set, 0, SEMAPHORE_SET_ALL, 8));
    number("get all nowhere", set_control(set, 0, SEMAPHORE_ALL, 8));
    number("command", set_control(set, 0, 99, 0));
    set_report(set);
    static struct operation operations[501];
    number("none", operate_within(set, operations, 0, -1));
    number("too many operations", operate_within(set, operations, 501, -1));
    number("nowhere", operate_within(set, (struct operation *)8, 1, -1));
    number("outside", operate_one(set, 3, 1, 0));
    number("overflow", operate_one(set, 0, 32767, 0));
    // 一つでも進めなければ、どれも変えない。
    operations[0] = (struct operation){0, -1, 0};
    operations[1] = (struct operation){2, -1, IPC_DONT_WAIT};
    number("all or nothing", operate_within(set, operations, 2, -1));
    values_of("all", set, 3);
    operations[1] = (struct operation){1, 3, 0};
    operations[2] = (struct operation){1, -5, 0};
    number("in order", operate_within(set, operations, 3, -1));
    values_of("all", set, 3);
    number("pid", set_control(set, 1, SEMAPHORE_PID, 0) == self);
    operations[0] = (struct operation){2, 0, 0};
    number("zero", operate_within(set, operations, 1, -1));
    number("timed out", operate_within(set, (struct operation[]){{2, -1, 0}}, 1, 20));
    number("zero time", operate_within(set, (struct operation[]){{2, -1, 0}}, 1, 0));
    long long bad[2] = {0, 1000000000};
    number("bad time", call4(CALL_SEMTIMEDOP, (word)set, (word)operations, 1, (word)bad));
    set_control(set, 0, IPC_REMOVE, 0);
}

static void set_settings(void) {
    static struct set_state state;
    static int limits[10];
    sword set = set_of(0, 2, 0600);
    set_control(set, 0, IPC_STATE, (word)&state);
    state.mode = 0400;
    number("set", set_control(set, 0, IPC_SETTING, (word)&state));
    number("read only value", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("read only set", set_control(set, 0, SEMAPHORE_SET_VALUE, 1));
    number("read only operate", operate_one(set, 0, 1, 0));
    number("read only zero", operate_one(set, 0, 0, 0));
    state.mode = 0600;
    state.user = (unsigned int)-1;
    number("no user", set_control(set, 0, IPC_SETTING, (word)&state));
    number("limits", set_control(0, 0, IPC_LIMITS, (word)limits) >= 0);
    for (int at = 1; at < 10; at++)
        if (at != 3 && at != 6 && at != 7) number("limit", limits[at]);
    number("info", set_control(0, 0, SEMAPHORE_LIMITS, (word)limits) >= 0);
    set_control(set, 0, SEMAPHORE_SET_VALUE, 1);
    sword highest = set_control(0, 0, IPC_LIMITS, (word)limits);
    int found = 0, any = 0;
    for (sword at = 0; at <= highest; at++) {
        if (set_control(at, 0, SEMAPHORE_STATE_PLACE, (word)&state) == set) found = (int)state.semaphores;
        if (set_control(at, 0, SEMAPHORE_ANY, (word)&state) == set) any = (int)state.semaphores;
    }
    number("by place", found);
    number("by any", any);
    set_control(set, 0, IPC_REMOVE, 0);
}

// 子が `count` 個の待ちになるまで待つ。
static void until_waiting(sword set, int which, int command, int count) {
    while (set_control(set, which, command, 0) != count) pause_for(5);
}

static void set_waits(void) {
    sword set = set_of(0, 2, 0600);
    sword child = fork_process();
    if (child == 0) {
        number("child took", operate_one(set, 0, -2, 0));
        number("child zero", operate_one(set, 1, 0, 0));
        number("child removed", operate_one(set, 0, -1, 0));
        leave(0);
    }
    // (親は、子が終わるまで書かない)
    sword seen[4];
    until_waiting(set, 0, SEMAPHORE_WAITING, 1);
    seen[0] = set_control(set, 0, SEMAPHORE_ZERO, 0);
    set_control(set, 1, SEMAPHORE_SET_VALUE, 1);
    operate_one(set, 0, 1, 0);
    seen[1] = set_control(set, 0, SEMAPHORE_WAITING, 0);
    operate_one(set, 0, 1, 0);
    // (待っていた子の操作は、起こした側の呼び出しの中で済んでいる)
    seen[2] = set_control(set, 0, SEMAPHORE_VALUE, 0);
    seen[3] = set_control(set, 0, SEMAPHORE_PID, 0) == child;
    until_waiting(set, 1, SEMAPHORE_ZERO, 1);
    operate_one(set, 1, -1, 0);
    until_waiting(set, 0, SEMAPHORE_WAITING, 1);
    set_control(set, 0, IPC_REMOVE, 0);
    reap(child);
    number("waiting for zero", seen[0]);
    number("still waiting", seen[1]);
    number("taken already", seen[2]);
    number("by child", seen[3]);

    // 終わると戻る操作 (SEM_UNDO)。
    set = set_of(0, 2, 0600);
    set_control(set, 0, SEMAPHORE_SET_VALUE, 3);
    child = fork_process();
    if (child == 0) {
        operate_one(set, 0, -2, SEMAPHORE_UNDO);
        operate_one(set, 1, 5, SEMAPHORE_UNDO);
        number("held", set_control(set, 0, SEMAPHORE_VALUE, 0));
        leave(0);
    }
    reap(child);
    number("restored", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("restored other", set_control(set, 1, SEMAPHORE_VALUE, 0));
    number("restored by", set_control(set, 0, SEMAPHORE_PID, 0) == child);

    // 値を置くと戻し方は消える。戻すと 0 より下なら 0。
    child = fork_process();
    if (child == 0) {
        operate_one(set, 0, -1, SEMAPHORE_UNDO);
        set_control(set, 0, SEMAPHORE_SET_VALUE, 9);
        operate_one(set, 1, 4, SEMAPHORE_UNDO);
        operate_one(set, 1, -3, 0);
        leave(0);
    }
    reap(child);
    number("cleared", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("floored", set_control(set, 1, SEMAPHORE_VALUE, 0));

    // 終わる子の戻しで、待っている子が進む。
    set_control(set, 0, SEMAPHORE_SET_VALUE, 1);
    child = fork_process();
    if (child == 0) {
        operate_one(set, 0, -1, SEMAPHORE_UNDO);
        until_waiting(set, 0, SEMAPHORE_WAITING, 1);
        leave(0);
    }
    until_waiting(set, 0, SEMAPHORE_VALUE, 0);
    sword waiter = fork_process();
    if (waiter == 0) leave(operate_one(set, 0, -1, 0) == 0 ? 0 : 1);
    reap(child);
    reap(waiter);

    child = fork_process();
    if (child == 0) {
        operate_one(set, 0, -1, 0);
        leave(1);
    }
    until_waiting(set, 0, SEMAPHORE_WAITING, 1);
    call3(CALL_KILL, (word)child, 9, 0);
    reap(child);
    number("nobody waits", set_control(set, 0, SEMAPHORE_WAITING, 0));
#ifndef __aarch64__
    child = fork_process();
    if (child == 0) {
        word action[5] = {(word)queue_caught, 0x10000000 | 0x04000000, (word)queue_restore, 0, 0};
        call4(CALL_SIGACTION, 10, (word)action, 0, 8);
        number("interrupted", operate_one(set, 0, -1, 0));
        leave(0);
    }
    until_waiting(set, 0, SEMAPHORE_WAITING, 1);
    call3(CALL_KILL, (word)child, 10, 0);
    reap(child);
#endif
    set_control(set, 0, IPC_REMOVE, 0);
}

#ifdef __i386__
// i386 の `ipc` にまとめた呼び出し。`semctl` の引数は、番地の指す先にある。
static void set_old_calls(void) {
    static unsigned short state[22];
    static struct operation operation = {0, 2, 0};
    static struct { int seconds, nanos; } time = {0, 1000000};
    static word argument;
    sword set = multiplexed(2, 0, 1, 0600, 0, 0);
    number("old made", set >= 0);
    number("old operate", multiplexed(1, (word)set, 1, 0, (word)&operation, 0));
    number("old value", multiplexed(3, (word)set, 0, SEMAPHORE_VALUE, (word)&argument, 0));
    argument = 7;
    number("old set", multiplexed(3, (word)set, 0, SEMAPHORE_SET_VALUE, (word)&argument, 0));
    argument = (word)state;
    number("old stat", multiplexed(3, (word)set, 0, IPC_STATE, (word)&argument, 0));
    number("old mode", state[6]);
    number("old count", state[20]);
    number("no argument", multiplexed(3, (word)set, 0, SEMAPHORE_VALUE, 0, 0));
    operation.change = -100;
    number("old timed", multiplexed(4, (word)set, 1, 0, (word)&operation, (word)&time));
    number("old removed", multiplexed(3, (word)set, 0, IPC_REMOVE, (word)&argument, 0));
}
#endif

static void semaphores(void) {
    set_names();
    set_values();
    set_settings();
    set_waits();
#ifdef __i386__
    set_old_calls();
#endif
}
