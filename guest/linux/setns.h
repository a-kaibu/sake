// `setns` の場面。process.c が pidfd.h の後に取り込む。始めの名前空間の番号は機械で替わるので書かない。

#ifdef __aarch64__
enum { CALL_SETNS = 268 };
#elif defined(__x86_64__)
enum { CALL_SETNS = 308 };
#else
enum { CALL_SETNS = 346 };
#endif

enum { NEW_TIME = 0x80, NEW_MOUNT = 0x20000, NEW_CGROUP = 0x2000000, NEW_PID = 0x20000000, NEW_NET = 0x40000000, MOVED_KEY = 0x5a4b4321 };

static sword set_ns(sword fd, word type) { return call3(CALL_SETNS, (word)fd, type, 0); }

static void setns_node(const char *title) {
    static char room[390];
    call3(CALL_UNAME, (word)room, 0, 0);
    put(title, length(title));
    put(" ", 1);
    // 始めの名前は機械で替わる。
    const char *name = same(room + 65, "keeper") || same(room + 65, "joined") ? room + 65 : "first";
    put(name, length(name));
    put("\n", 1);
}

// `/proc/<pid>/ns/<kind>` を開く。
static sword setns_open(sword pid, const char *kind) {
    static char path[64];
    word at = 0;
    for (const char *head = "/proc/"; *head; head++) path[at++] = *head;
    char digits[16];
    word count = 0;
    for (word rest = (word)pid; count == 0 || rest; rest /= 10) digits[count++] = (char)('0' + rest % 10);
    while (count) path[at++] = digits[--count];
    for (const char *middle = "/ns/"; *middle; middle++) path[at++] = *middle;
    for (; *kind; kind++) path[at++] = *kind;
    path[at] = 0;
    return userns_open(path, 0);
}

static void setns_refusals(void) {
    sword file = userns_open("/dev/null", 0);
    number("closed", set_ns(999, 0));
    number("not a namespace", set_ns(file, 0));
    static const char *const kinds[] = {"/proc/self/ns/user", "/proc/self/ns/uts", "/proc/self/ns/ipc", "/proc/self/ns/mnt", "/proc/self/ns/pid", "/proc/self/ns/net", "/proc/self/ns/cgroup", "/proc/self/ns/time"};
    for (word at = 0; at < sizeof kinds / sizeof kinds[0]; at++) {
        sword fd = userns_open(kinds[at], 0);
        put(kinds[at], length(kinds[at]));
        put("\n", 1);
        number("own", set_ns(fd, 0));
        number("wrong type", set_ns(fd, NEW_UTS | NEW_IPC));
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
    sword self = pidfd_open(call3(CALL_GETPID, 0, 0, 0), 0);
    number("no flags", set_ns(self, 0));
    number("other flag", set_ns(self, 1));
    number("self user", set_ns(self, NEW_USER));
    number("self uts", set_ns(self, NEW_UTS));
    call3(CALL_CLOSE, (word)self, 0, 0);
    call3(CALL_CLOSE, (word)file, 0, 0);
}

// 名前を付けた名前空間を作って待つ子。`ready` に知らせ、`go` が閉じるまで居る。
static sword setns_keeper(int *ready, int *go) {
    sword pid = fork_process();
    if (pid == 0) {
        char byte = 0;
        call3(CALL_CLOSE, (word)go[1], 0, 0);
        number("keeper unshare", call3(CALL_UNSHARE, NEW_USER | NEW_UTS | NEW_IPC, 0, 0));
        number("keeper name", call3(CALL_SETHOSTNAME, (word) "keeper", 6, 0));
        number("keeper queue", queue_of(MOVED_KEY, IPC_CREATE | IPC_EXCLUSIVE | 0600));
        call3(SYS_write, (word)ready[1], (word)&byte, 1);
        call3(SYS_read, (word)go[0], (word)&byte, 1);
        leave(0);
    }
    return pid;
}

static void setns_descriptors(void) {
    int ready[2] = {-1, -1}, go[2] = {-1, -1};
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    sword pid = setns_keeper(ready, go);
    char byte = 0;
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    sword user = setns_open(pid, "user");
    sword uts = setns_open(pid, "uts");
    sword ipc = setns_open(pid, "ipc");
    number("opened", user >= 0 && uts >= 0 && ipc >= 0);
    number("uts before user", set_ns(uts, NEW_UTS));
    setns_node("outside");
    call3(CALL_CLOSE, (word)go[1], 0, 0);
    reap(pid);
    // 開いた記述子が、誰も居なくなった名前空間を残す。
    number("join user", set_ns(user, NEW_USER));
    number("join user again", set_ns(user, NEW_USER));
    number("join uts", set_ns(uts, 0));
    setns_node("inside");
    number("rename", call3(CALL_SETHOSTNAME, (word) "joined", 6, 0));
    setns_node("renamed");
    number("queue outside", queue_of(MOVED_KEY, 0) >= 0);
    number("join ipc", set_ns(ipc, NEW_IPC));
    number("queue inside", queue_of(MOVED_KEY, 0) >= 0);
    call3(CALL_CLOSE, (word)user, 0, 0);
    call3(CALL_CLOSE, (word)uts, 0, 0);
    call3(CALL_CLOSE, (word)ipc, 0, 0);
    number("still there", queue_of(MOVED_KEY, 0) >= 0);
}

static void setns_process(void) {
    int ready[2] = {-1, -1}, go[2] = {-1, -1};
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)go, 0, 0);
    sword pid = setns_keeper(ready, go);
    char byte = 0;
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    sword held = pidfd_open(pid, 0);
    number("uts alone", set_ns(held, NEW_UTS));
    number("with net", set_ns(held, NEW_USER | NEW_UTS | NEW_NET));
    setns_node("unchanged");
    number("all", set_ns(held, NEW_USER | NEW_UTS | NEW_IPC));
    setns_node("inside");
    number("queue inside", queue_of(MOVED_KEY, 0) >= 0);
    call3(CALL_CLOSE, (word)go[1], 0, 0);
    reap(pid);
    number("gone", set_ns(held, NEW_UTS));
    call3(CALL_CLOSE, (word)held, 0, 0);
}

static void setns_scene(void) {
    void (*const parts[])(void) = {setns_refusals, setns_descriptors, setns_process};
    for (word at = 0; at < sizeof parts / sizeof parts[0]; at++) {
        sword pid = fork_process();
        if (pid == 0) {
            parts[at]();
            leave(0);
        }
        reap(pid);
    }
}
