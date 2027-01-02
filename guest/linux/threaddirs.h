// `/proc/<番号>/task` と `/proc/thread-self` の場面。caught.c が取り込む。番号は実行ごとに違うので、互いの関係だけを書く。

static char seen_text[4096];
static char made_path[96];
static u32 directory_pid, directory_tid;

static char *append_text(char *at, const char *more) {
    while (*more) *at++ = *more++;
    return at;
}

static char *append_number(char *at, u32 value) {
    char digits[10];
    int count = 0;
    do {
        digits[count++] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    while (count) *at++ = digits[--count];
    return at;
}

// `head` と番号と `tail` をつないだ名前。
static const char *numbered_path(const char *head, u32 value, const char *tail) {
    *append_text(append_number(append_text(made_path, head), value), tail) = 0;
    return made_path;
}

static sword read_file(const char *path) {
    sword fd = call3(CALL_OPEN, (word)path, 0, 0);
    if (fd < 0) return fd;
    sword got = call3(CALL_READ, (word)fd, (word)seen_text, sizeof seen_text - 1);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    seen_text[got < 0 ? 0 : got] = 0;
    return got;
}

static void show_file(const char *title, const char *path) {
    sword got = read_file(path);
    if (got < 0) {
        line(title, (word)got);
        return;
    }
    text(title);
    text("=");
    put(seen_text, (word)got);
}

static void written(const char *title, const char *path, const char *data) {
    sword fd = call3(CALL_OPEN, (word)path, 1, 0);
    line(title, fd < 0 ? (word)fd : (word)call3(CALL_WRITE, (word)fd, (word)data, length(data)));
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
}

static int begins(const char *text_, const char *wanted) {
    while (*wanted) {
        if (*text_++ != *wanted++) return 0;
    }
    return 1;
}

// 読んだ内容に `label` と番号の行があるか。
static int field_is(const char *label, u32 value) {
    static char wanted[64];
    *append_text(append_number(append_text(append_text(wanted, "\n"), label), value), "\n") = 0;
    for (const char *at = seen_text; *at; at++) {
        if (begins(at, wanted)) return 1;
    }
    return 0;
}

static int link_is(const char *path, const char *wanted) {
    static char target[256];
    sword got = call3(CALL_READ_LINK, (word)path, (word)target, sizeof target);
    if (got != (sword)length(wanted)) return 0;
    target[got] = 0;
    return begins(target, wanted);
}

static int thread_self_is(u32 process, u32 thread) {
    static char wanted[64];
    *append_number(append_text(append_number(wanted, process), "/task/"), thread) = 0;
    return link_is("/proc/thread-self", wanted);
}

// ディレクトリの名前の数と、`first`・`second` の現れる位置 (現れなければ 0)。根の並びは実行ごとに違うので、現れるかだけを書く。
static void listed_numbers(const char *path, u32 first, u32 second) {
    static char entries[2048];
    static char name[16];
    word count = 0, at_first = 0, at_second = 0, kind = 0;
    sword fd = call3(CALL_OPEN, (word)path, 0, 0);
    if (fd < 0) {
        line("not listed", (word)fd);
        return;
    }
    for (sword got; (got = call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries)) > 0;) {
        for (sword at = 0; at < got;) {
            const unsigned char *entry = (const unsigned char *)entries + at;
            const char *found = (const char *)entry + 19;
            count++;
            *append_number(name, first) = 0;
            if (same(found, name)) at_first = count, kind = entry[18];
            *append_number(name, second) = 0;
            if (same(found, name)) at_second = count;
            at += entry[16] | entry[17] << 8;
        }
    }
    call3(CALL_CLOSE, (word)fd, 0, 0);
    int root = same(path, "/proc");
    line("first at", root ? at_first != 0 : at_first);
    line("second at", root ? at_second != 0 : at_second);
    line("kind", kind);
    if (!root) line("entries", count);
}

// ディレクトリのつながりの数と種類。
static void directory_links(const char *title, const char *path) {
    static u32 room[64];
    sword answer = call5(CALL_STATX, (word)-100, (word)path, 0, 0x7FF, (word)room);
    if (answer < 0) {
        line(title, (word)answer);
        return;
    }
    line(title, room[4]);
    line("mode", room[7] & 0xFFFF);
}

static int looks_around(void) {
    u32 tid = own_number();
    directory_tid = tid;
    written("own name", "/proc/thread-self/comm", "worker");
    line("own link", thread_self_is(directory_pid, tid));
    show_file("from link", "/proc/thread-self/comm");
    set(&stage, 1);
    while_is(&stage, 1);
    show_file("renamed by other", "/proc/thread-self/comm");
    written("rename leader", "/proc/self/comm", "chief");
    return 0;
}

static void look_at_thread(u32 pid, u32 tid) {
    listed_numbers("/proc/self/task", pid, tid);
    directory_links("task links", "/proc/self/task");
    directory_links("one links", numbered_path("/proc/self/task/", tid, ""));
    show_file("thread comm", numbered_path("/proc/self/task/", tid, "/comm"));
    show_file("outer comm", numbered_path("/proc/", tid, "/comm"));
    sword got = read_file(numbered_path("/proc/self/task/", tid, "/stat"));
    static char wanted[32];
    *append_text(append_number(wanted, tid), " (worker) ") = 0;
    line("stat", got > 0 && begins(seen_text, wanted));
    read_file(numbered_path("/proc/self/task/", tid, "/status"));
    line("status process", field_is("Tgid:\t", pid));
    line("status thread", field_is("Pid:\t", tid));
    line("status space", field_is("NSpid:\t", tid));
    line("status threads", field_is("Threads:\t", 2));
    line("maps", read_file(numbered_path("/proc/self/task/", tid, "/maps")) > 0);
    line("cmdline", (word)read_file(numbered_path("/proc/self/task/", tid, "/cmdline")));
    static char program[256];
    sword size = call3(CALL_READ_LINK, (word) "/proc/self/exe", (word)program, sizeof program - 1);
    program[size < 0 ? 0 : size] = 0;
    line("program", link_is(numbered_path("/proc/self/task/", tid, "/exe"), program));
    listed_numbers("/proc", pid, tid);
    listed_numbers(numbered_path("/proc/", tid, "/task"), pid, tid);
    directory_links("outer links", numbered_path("/proc/", tid, ""));
    show_file("up", numbered_path("/proc/", tid, "/task/../comm"));
    line("no nested", (word)read_file(numbered_path("/proc/self/task/", tid, "/task")));
    line("no other", (word)read_file("/proc/self/task/1/comm"));
    line("leader entry", (word)read_file(numbered_path("/proc/self/task/", pid, "/comm")));
}

static void thread_directories(void) {
    if (!readable()) return;
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    u32 pid = (u32)call3(CALL_GETPID, 0, 0, 0);
    directory_pid = pid;
    line("alone link", thread_self_is(pid, pid));
    written("first name", "/proc/self/comm", "leader");
    directory_links("alone links", "/proc/self/task");
    if (start_thread(looks_around) < 0) leave(122);
    while_is(&stage, 0);
    u32 tid = directory_tid;
    look_at_thread(pid, tid);
    written("rename other", numbered_path("/proc/self/task/", tid, "/comm"), "renamed");
    show_file("own comm", "/proc/self/comm");
    set(&stage, 2);
    wait_thread();
    while (call3(CALL_TGKILL, pid, tid, 0) == 0) sleep_for(1);
    show_file("leader renamed", "/proc/self/comm");
    listed_numbers("/proc/self/task", pid, tid);
    line("gone inner", (word)read_file(numbered_path("/proc/self/task/", tid, "/comm")));
    line("gone outer", (word)read_file(numbered_path("/proc/", tid, "/comm")));
}

static int spins(void) {
    static volatile u32 never;
    while_is(&never, 0);
    return 0;
}

static int leaves_group(void) { return (int)call3(CALL_EXIT_GROUP, 0, 0, 0); }

static int replaces_listing(void) {
    const char *arguments[] = {"caught", "threads_listed", 0};
    call3(CALL_EXECVE_THREAD, (word) "/proc/self/exe", (word)arguments, 0);
    return 112;
}

// execve の後の、スレッドの並び。
static void threads_listed(void) {
    u32 pid = (u32)call3(CALL_GETPID, 0, 0, 0);
    listed_numbers("/proc/self/task", pid, pid);
}

// 子のプロセスで `run` のスレッドを作り、長は終わりを待つ。
static sword forked_with(int (*run)(void)) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        listed_numbers("/proc/self/task", (u32)call3(CALL_GETPID, 0, 0, 0), 1);
        if (start_thread(run) < 0) leave(124);
        spins();
    }
    return pid;
}

static void thread_directories_ended(void) {
    if (!readable()) return;
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    sword pid = forked_with(leaves_group);
    // 受け取られていないプロセスには、長のスレッドだけが残る。
    char found = 0;
    while (found != 'Z') {
        read_file(numbered_path("/proc/", (u32)pid, "/stat"));
        for (const char *at = seen_text; *at; at++) {
            if (*at == ')') found = at[2];
        }
        sleep_for(1);
    }
    listed_numbers(numbered_path("/proc/", (u32)pid, "/task"), (u32)pid, 1);
    reap(pid);
    line("reaped", (word)read_file(numbered_path("/proc/", (u32)pid, "/task")));
    reap(forked_with(replaces_listing));
}
