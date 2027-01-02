// PID の名前空間の場面。process.c が cgroupns.h の後に取り込む。名前空間の外の番号は機械で替わるので書かず、比べた結果だけを書く。

enum { PIDNS_WAITING = 1, PIDNS_STOPPED = 2, PIDNS_USER_1 = 10, PIDNS_TERMINATE = 15, PIDNS_KILL = 9, PIDNS_STOP = 19 };

static sword pidns_self(void) { return call3(CALL_GETPID, 0, 0, 0); }
static sword pidns_kill(sword pid, int signal) { return call3(CALL_KILL, (word)pid, (word)signal, 0); }

// `/proc/self/ns` の `pid` と `pid_for_children` を読む。指すものが無ければ、その失敗を書く。
static void pidns_links(const char *first) {
    static char own[64], children[64];
    timens_link("/proc/self/ns/pid", own);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)"/proc/self/ns/pid_for_children", (word)children, 63);
    number("own is first", same(own, first));
    if (got < 0) {
        number("for children", got);
        return;
    }
    children[got] = 0;
    number("for children is own", same(own, children));
}

// 閉じられるまで読み続ける。
static void pidns_block(int read_end) {
    char byte;
    call3(SYS_read, (word)read_end, (word)&byte, 1);
}

// 名前空間の番号 1 の中。`outside` は、作った側の始めの名前空間の番号。
static void pidns_first(sword outside, int alive) {
    number("first", pidns_self());
    number("first parent", call3(CALL_GETPPID, 0, 0, 0));
    number("outer number", pidns_kill(outside, 0));
    number("signal self", pidns_kill(1, PIDNS_TERMINATE));
    number("kill self", pidns_kill(1, PIDNS_KILL));
    number("stop self", pidns_kill(1, PIDNS_STOP));
    sword child = fork_process();
    if (child == 0) {
        number("second", pidns_self());
        number("second parent", call3(CALL_GETPPID, 0, 0, 0));
        number("signal first", pidns_kill(1, PIDNS_TERMINATE));
        number("kill first", pidns_kill(1, PIDNS_KILL));
        leave(0);
    }
    number("child seen", child);
    reap(child);
    // 親が先に終わった子は、番号 1 が引き取る。
    int go[2] = {-1, -1};
    call3(CALL_PIPE, (word)go, 0, 0);
    sword middle = fork_process();
    if (middle == 0) {
        if (fork_process() == 0) {
            call3(CALL_CLOSE, (word)go[1], 0, 0);
            pidns_block(go[0]);
            number("adopted by", call3(CALL_GETPPID, 0, 0, 0));
            leave(0);
        }
        leave(0);
    }
    number("middle", middle);
    reap(middle);
    call3(CALL_CLOSE, (word)go[1], 0, 0);
    int status = -1;
    number("adopted", wait_for(-1, &status, 0));
    number("adopted status", status);
    number("no more", wait_for(-1, &status, 0));
    // 番号 1 が終わるときに残っている子は、終わらされる。`alive` の書く端を持ったまま、読み続ける。
    int never[2] = {-1, -1};
    call3(CALL_PIPE, (word)never, 0, 0);
    if (fork_process() == 0) pidns_block(never[0]);
    call3(CALL_CLOSE, (word)alive, 0, 0);
    leave(7);
}

static void pidns_unshared(const char *first) {
    sword self = pidns_self();
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_PID, 0, 0));
    number("own number stays", pidns_self() == self);
    pidns_links(first);
    number("again", call3(CALL_UNSHARE, NEW_PID, 0, 0));
    int alive[2] = {-1, -1};
    int go[2] = {-1, -1};
    call3(CALL_PIPE, (word)alive, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        call3(CALL_CLOSE, (word)alive[0], 0, 0);
        call3(CALL_CLOSE, (word)go[1], 0, 0);
        // 作った側が書き終えるまで待つ。
        pidns_block(go[0]);
        pidns_first(self, alive[1]);
    }
    call3(CALL_CLOSE, (word)alive[1], 0, 0);
    number("first seen outside", pid > 1);
    pidns_links(first);
    call3(CALL_CLOSE, (word)go[1], 0, 0);
    reap(pid);
    char byte;
    number("all gone", call3(SYS_read, (word)alive[0], (word)&byte, 1));
    number("fork after", fork_process());
}

// 名前空間の外から番号 1 へ送るシグナル。
static void pidns_from_outside(void) {
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_PID, 0, 0));
    int never[2] = {-1, -1};
    call3(CALL_PIPE, (word)never, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        pidns_block(never[0]);
        leave(1);
    }
    int status = -1;
    number("terminate", pidns_kill(pid, PIDNS_TERMINATE));
    number("user signal", pidns_kill(pid, PIDNS_USER_1));
    number("still there", wait_for(pid, &status, PIDNS_WAITING));
    number("stop", pidns_kill(pid, PIDNS_STOP));
    number("stopped", wait_for(pid, &status, PIDNS_STOPPED) == pid);
    number("stopped status", status);
    number("kill", pidns_kill(pid, PIDNS_KILL));
    reap(pid);
}

static void pidns_cloned(void) {
    sword self = pidns_self();
    sword pid = call5(CALL_CLONE, NEW_USER | NEW_PID | SIGCHLD, 0, 0, 0, 0);
    if (pid == 0) {
        number("cloned", pidns_self());
        number("cloned parent", call3(CALL_GETPPID, 0, 0, 0));
        leave(0);
    }
    reap(pid);
    number("parent number stays", pidns_self() == self);
    sword next = fork_process();
    if (next == 0) {
        number("next is outside", pidns_self() > 1);
        leave(0);
    }
    reap(next);
}

// `setns` で入ると、後の子がその名前空間に生まれる。
static void pidns_joined(void) {
    number("unshare", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    int never[2] = {-1, -1};
    call3(CALL_PIPE, (word)never, 0, 0);
    sword first = call5(CALL_CLONE, NEW_PID | SIGCHLD, 0, 0, 0, 0);
    if (first == 0) {
        pidns_block(never[0]);
        leave(1);
    }
    sword held = setns_open(first, "pid");
    number("kind", call3(CALL_IOCTL, (word)held, 0xB703, 0));
    number("parent", call3(CALL_IOCTL, (word)held, 0xB702, 0) >= 0);
    sword self = pidns_self();
    number("join", set_ns(held, NEW_PID));
    number("own number stays", pidns_self() == self);
    sword child = fork_process();
    if (child == 0) {
        number("joined", pidns_self());
        number("joined parent", call3(CALL_GETPPID, 0, 0, 0));
        leave(0);
    }
    reap(child);
    number("kill", pidns_kill(first, PIDNS_KILL));
    reap(first);
    call3(CALL_CLOSE, (word)held, 0, 0);
}

static void pidns_scene(void) {
    static char first[64];
    timens_link("/proc/self/ns/pid", first);
    number("without user", call3(CALL_UNSHARE, NEW_PID, 0, 0));
    static void (*const parts[])(void) = {pidns_from_outside, pidns_cloned, pidns_joined};
    sword pid = fork_process();
    if (pid == 0) {
        pidns_unshared(first);
        leave(0);
    }
    reap(pid);
    for (word at = 0; at < sizeof parts / sizeof parts[0]; at++) {
        pid = fork_process();
        if (pid == 0) {
            parts[at]();
            leave(0);
        }
        reap(pid);
    }
}
