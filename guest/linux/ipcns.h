// IPC の名前空間の場面。process.c が uts.h の後に取り込む。始めの名前空間の番号は機械で替わるので、
// 新しい名前空間の中の番号だけを書く。

enum { NEW_IPC = 0x08000000, SAME_UNDO = 0x40000, OUTER_KEY = 0x5a4b1234 };

static void ipc_link(char *out) {
    sword got = call4(CALL_READLINKAT, (word)-100, (word) "/proc/self/ns/ipc", (word)out, 63);
    out[got > 0 ? got : 0] = 0;
}

// 鍵 `OUTER_KEY` の三つの種類が、今の名前空間にあるか。
static void ipc_find(void) {
    number("find queue", queue_of(OUTER_KEY, 0) >= 0);
    number("find set", set_of(OUTER_KEY, 0, 0) >= 0);
    number("find segment", segment_of(OUTER_KEY, 0, 0) >= 0);
}

// 新しい名前空間で同じ鍵を作る。番号は 0 から。
static void ipc_make(void) {
    number("queue", queue_of(OUTER_KEY, IPC_CREATE | IPC_EXCLUSIVE | 0600));
    number("set", set_of(OUTER_KEY, 1, IPC_CREATE | IPC_EXCLUSIVE | 0600));
    sword segment = segment_of(OUTER_KEY, SEGMENT_PAGE, IPC_CREATE | IPC_EXCLUSIVE | 0600);
    number("segment", segment);
    sword at = attach(segment, 0, 0);
    number("attach", outcome(at));
    if (attached_ok(at)) {
        number("fresh", *(volatile char *)at);
        *(volatile char *)at = 'i';
        number("detach", detach((word)at));
    }
}

static void ipc_inside(sword queue, sword set, sword segment, sword at) {
    static char before[64], after[64];
    static short operation[3] = {0, 1, SEMAPHORE_UNDO};
    number("operate", call4(CALL_SEMTIMEDOP, (word)set, (word)operation, 1, 0));
    ipc_link(before);
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_IPC, 0, 0));
    ipc_link(after);
    number("same namespace", same(before, after));
    number("kind", uts_ask("/proc/self/ns/ipc", 0xB703));
    number("owner", uts_ask("/proc/self/ns/ipc", 0xB701));
    ipc_find();
    static struct queue_state state;
    number("old queue", queue_control(queue, IPC_STATE, &state));
    number("old attach", outcome(attach(segment, 0, 0)));
    // 対応づけた番地は、名前空間を移っても残る。
    number("kept", *(volatile char *)at);
    number("old detach", detach((word)at));
    ipc_make();
    ipc_find();
    sword pid = fork_process();
    if (pid == 0) {
        ipc_find();
        number("forked remove", queue_control(queue_of(OUTER_KEY, 0), IPC_REMOVE, 0));
        leave(0);
    }
    reap(pid);
    ipc_find();
    pid = call5(CALL_CLONE, NEW_IPC | SIGCHLD, 0, 0, 0, 0);
    if (pid == 0) {
        ipc_find();
        ipc_make();
        leave(0);
    }
    number("clone", pid < 0 ? pid : 1);
    if (pid > 0) reap(pid);
    ipc_find();
    sword shared = call5(CALL_CLONE, NEW_IPC | SAME_UNDO | SIGCHLD, 0, 0, 0, 0);
    if (shared == 0) leave(0);
    number("shared undo", shared < 0 ? shared : 1);
    if (shared > 0) reap(shared);
    number("again", call3(CALL_UNSHARE, NEW_IPC, 0, 0));
    ipc_find();
}

// 取り消しの並びの分け合いをやめると、戻す操作はその時に戻る。
static void ipc_drop_undo(void) {
    static short operation[3] = {0, 1, SEMAPHORE_UNDO};
    sword set = set_of(0, 1, IPC_CREATE | 0600);
    number("operate", call4(CALL_SEMTIMEDOP, (word)set, (word)operation, 1, 0));
    number("value before", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("drop undo", call3(CALL_UNSHARE, SAME_UNDO, 0, 0));
    number("value after", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("remove", set_control(set, 0, IPC_REMOVE, 0));
}

static void ipcns(void) {
    ipc_drop_undo();
    number("alone", call3(CALL_UNSHARE, NEW_IPC, 0, 0));
    sword refused = call5(CALL_CLONE, NEW_IPC | SIGCHLD, 0, 0, 0, 0);
    if (refused == 0) leave(0);
    number("clone alone", refused < 0 ? refused : 1);
    if (refused > 0) reap(refused);
    sword queue = queue_of(OUTER_KEY, IPC_CREATE | 0600);
    sword set = set_of(OUTER_KEY, 1, IPC_CREATE | 0600);
    sword segment = segment_of(OUTER_KEY, SEGMENT_PAGE, IPC_CREATE | 0600);
    sword at = attach(segment, 0, 0);
    number("made", queue >= 0 && set >= 0 && segment >= 0 && attached_ok(at));
    if (!attached_ok(at)) return;
    *(volatile char *)at = 'o';
    sword pid = fork_process();
    if (pid == 0) {
        ipc_inside(queue, set, segment, at);
        leave(0);
    }
    reap(pid);
    // 子の操作は、子が名前空間を移った時に戻る。子の作ったものは見えない。
    number("value", set_control(set, 0, SEMAPHORE_VALUE, 0));
    number("outer kept", *(volatile char *)at);
    ipc_find();
    number("remove queue", queue_control(queue, IPC_REMOVE, 0));
    number("remove set", set_control(set, 0, IPC_REMOVE, 0));
    number("remove segment", segment_control(segment, IPC_REMOVE, 0));
    number("detach", detach((word)at));
}
