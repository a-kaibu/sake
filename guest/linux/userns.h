// 利用者の名前空間の場面。process.c が取り込む。番号は機械で替わるので、呼んだ人の番号と比べた答えを書く。

#ifdef __aarch64__
enum { CALL_GETEGID = 177, CALL_SETUID = 146, CALL_SETGID = 144, CALL_SETGROUPS = 159 };
#elif defined(__x86_64__)
enum { CALL_GETEGID = 108, CALL_SETUID = 105, CALL_SETGID = 106, CALL_SETGROUPS = 116 };
#else
enum { CALL_GETEGID = 202, CALL_SETUID = 213, CALL_SETGID = 214, CALL_SETGROUPS = 206 };
#endif

enum { NEW_USER = 0x10000000, NEW_UTS = 0x04000000 };

static sword userns_open(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, flags, 0600); }

// ファイルの内容を、見出しの後に書く。
static void userns_show(const char *path) {
    static char room[2048];
    sword fd = userns_open(path, 0);
    sword got = fd < 0 ? fd : call3(CALL_READ, (word)fd, (word)room, sizeof room);
    number(path, got < 0 ? got : (sword)(got > 0));
    if (got > 0) put(room, (word)got);
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
}

// `status` の、利用者と権限の行を書く。
static void userns_status(word bounding) {
    static char room[4096];
    sword fd = userns_open("/proc/self/status", 0);
    word used = 0;
    for (sword got; used < sizeof room && (got = call3(CALL_READ, (word)fd, (word)room + used, sizeof room - used)) > 0;) used += (word)got;
    call3(CALL_CLOSE, (word)fd, 0, 0);
    for (word start = 0, at = 0; at < used; at++) {
        if (room[at] != '\n') continue;
        char first = room[start], second = room[start + 1], third = room[start + 2];
        int ids = (first == 'U' && second == 'i') || (first == 'G' && second == 'i');
        int caps = first == 'C' && second == 'a' && third == 'p' && (room[start + 3] == 'E' || room[start + 3] == 'P' || (bounding && room[start + 3] == 'B'));
        if (ids || caps) put(room + start, at + 1 - start);
        start = at + 1;
    }
}

static void userns_write(const char *title, const char *path, const char *data) {
    sword fd = userns_open(path, 1);
    if (fd < 0) {
        number(title, fd);
        return;
    }
    number(title, call3(CALL_WRITE, (word)fd, (word)data, length(data)));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static unsigned userns_owner(const char *path) {
    static unsigned char status[256];
    call5(CALL_STATX, (word)-100, (word)path, 0, 0x7ff, (word)status);
    return *(unsigned *)(status + 20);
}

static void userns_ids(void) {
    number("user", call3(CALL_GETUID, 0, 0, 0));
    number("effective", call3(CALL_GETEUID, 0, 0, 0));
    number("group", call3(CALL_GETGID, 0, 0, 0));
    number("effective group", call3(CALL_GETEGID, 0, 0, 0));
    number("root owner", userns_owner("/"));
    number("own owner", userns_owner("owned"));
}

static void userns_link(char *out) {
    sword got = call4(CALL_READLINKAT, (word)-100, (word) "/proc/self/ns/user", (word)out, 63);
    out[got > 0 ? got : 0] = 0;
}

// 親が子の対応を書く。
static void userns_from_parent(unsigned user) {
    static int ready[2], done[2];
    static char byte, path[64], line[64];
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)done, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        number("child unshare", call3(CALL_UNSHARE, NEW_USER, 0, 0));
        call3(CALL_WRITE, (word)ready[1], (word)"r", 1);
        call3(CALL_READ, (word)done[0], (word)&byte, 1);
        number("mapped by the parent", call3(CALL_GETUID, 0, 0, 0));
        userns_show("/proc/self/uid_map");
        leave(0);
    }
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    // "/proc/<子>/uid_map" と "7 <利用者> 1"
    word at = 0, value = (word)pid;
    char digits[16];
    int count = 0;
    for (const char *from = "/proc/"; *from;) path[at++] = *from++;
    do digits[count++] = (char)('0' + value % 10); while (value /= 10);
    while (count) path[at++] = digits[--count];
    for (const char *from = "/uid_map"; *from;) path[at++] = *from++;
    path[at] = 0;
    at = 0;
    value = user;
    line[at++] = '7';
    line[at++] = ' ';
    do digits[count++] = (char)('0' + value % 10); while (value /= 10);
    while (count) line[at++] = digits[--count];
    line[at++] = ' ';
    line[at++] = '1';
    line[at] = 0;
    userns_write("parent writes", path, line);
    call3(CALL_WRITE, (word)done[1], (word)"d", 1);
    reap(pid);
}

// 呼んだ人の番号を 1 つ対応させる行。
static void userns_line(char *out, unsigned inside, unsigned outside, unsigned count) {
    unsigned values[3] = {inside, outside, count};
    word at = 0;
    for (word index = 0; index < 3; index++) {
        char digits[16];
        int used = 0;
        unsigned value = values[index];
        do digits[used++] = (char)('0' + value % 10); while (value /= 10);
        if (index) out[at++] = ' ';
        while (used) out[at++] = digits[--used];
    }
    out[at] = 0;
}

// 追う権限は、名前空間の持ち主から中へだけ届く。
static void userns_trace(void) {
#ifdef __aarch64__
    enum { CALL_TRACE = 117 };
#elif defined(__x86_64__)
    enum { CALL_TRACE = 101 };
#else
    enum { CALL_TRACE = 26 };
#endif
    enum { TRACE_ME = 0, TRACE_ATTACH = 16, TRACE_DETACH = 17, ALLOW_TRACER = 0x59616d61 };
    static int ready[2], done[2], status;
    static char byte;
    // (Yama のある機械でも、名前空間の判断だけが効くように、相手を限らない)
    call3(CALL_PRCTL, ALLOW_TRACER, (word)-1, 0);
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)done, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        call3(CALL_UNSHARE, NEW_USER, 0, 0);
        call3(CALL_PRCTL, ALLOW_TRACER, (word)-1, 0);
        number("attach outwards", call4(CALL_TRACE, TRACE_ATTACH, (word)call3(CALL_GETPPID, 0, 0, 0), 0, 0));
        call3(CALL_WRITE, (word)ready[1], (word)"r", 1);
        call3(CALL_READ, (word)done[0], (word)&byte, 1);
        number("trace me inside", call4(CALL_TRACE, TRACE_ME, 0, 0, 0));
        leave(0);
    }
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    number("attach inwards", call4(CALL_TRACE, TRACE_ATTACH, (word)pid, 0, 0));
    wait_for(pid, &status, 0);
    number("stopped", status);
    number("detach", call4(CALL_TRACE, TRACE_DETACH, (word)pid, 0, 0));
    call3(CALL_WRITE, (word)done[1], (word)"d", 1);
    reap(pid);
}

static void userns(void) {
    static char before[64], after[64], line[64];
    call3(CALL_CLOSE, (word)userns_open("owned", 0101), 0, 0);
    unsigned user = (unsigned)call3(CALL_GETUID, 0, 0, 0), group = (unsigned)call3(CALL_GETGID, 0, 0, 0);
    userns_show("/proc/self/uid_map");
    userns_show("/proc/self/gid_map");
    userns_show("/proc/self/setgroups");
    number("write initial", userns_open("/proc/self/uid_map", 1) >= 0);
    number("set groups", call3(CALL_SETGROUPS, 0, 0, 0));
    number("uts first", call3(CALL_UNSHARE, NEW_UTS, 0, 0));
    userns_trace();
    userns_from_parent(user);
    userns_link(before);
    number("unshare", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    userns_link(after);
    number("same namespace", same(before, after));
    userns_ids();
    userns_status(1);
    userns_show("/proc/self/uid_map");
    userns_show("/proc/self/gid_map");
    userns_show("/proc/self/setgroups");
    number("unmapped setuid", call3(CALL_SETUID, 0, 0, 0));
    number("unmapped nested", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    userns_line(line, 0, group, 1);
    userns_write("group before deny", "/proc/self/gid_map", line);
    userns_line(line, 0, 0, 1);
    userns_write("other user", "/proc/self/uid_map", line);
    userns_line(line, 0, user, 2);
    userns_write("two users", "/proc/self/uid_map", line);
    userns_write("words", "/proc/self/uid_map", "x");
    userns_write("nothing", "/proc/self/uid_map", "\n");
    userns_line(line, 0, user, 1);
    userns_write("user", "/proc/self/uid_map", line);
    userns_write("again", "/proc/self/uid_map", line);
    userns_write("setgroups word", "/proc/self/setgroups", "x");
    userns_write("deny", "/proc/self/setgroups", "deny");
    userns_line(line, 5, group, 1);
    userns_write("group", "/proc/self/gid_map", line);
    userns_write("allow", "/proc/self/setgroups", "allow");
    userns_ids();
    userns_status(1);
    userns_show("/proc/self/uid_map");
    userns_show("/proc/self/gid_map");
    userns_show("/proc/self/setgroups");
    number("set groups denied", call3(CALL_SETGROUPS, 0, 0, 0));
    number("setuid unmapped", call3(CALL_SETUID, 5, 0, 0));
    number("setuid", call3(CALL_SETUID, 0, 0, 0));
    number("setgid", call3(CALL_SETGID, 5, 0, 0));
    number("setgid unmapped", call3(CALL_SETGID, 0, 0, 0));
    number("chown group", call5(CALL_FCHOWNAT, (word)-100, (word) "owned", (word)-1, 5, 0));
    number("chown unmapped", call5(CALL_FCHOWNAT, (word)-100, (word) "owned", 7, (word)-1, 0));
    number("chown missing", call5(CALL_FCHOWNAT, (word)-100, (word) "missing", 7, (word)-1, 0));
    number("chown root", call5(CALL_FCHOWNAT, (word)-100, (word) "/", 0, (word)-1, 0));
    // 名前空間の権限は、対応のある持ち主のものの許しを越える。
    number("closed file", userns_open("closed", 0101) >= 0);
    number("close it", call3(CALL_FCHMODAT, (word)-100, (word) "closed", 0));
    number("read closed", userns_open("closed", 0) >= 0);
    number("closed directory", call3(CALL_MKDIRAT, (word)-100, (word) "shut", 0));
    number("create inside", userns_open("shut/inside", 0101) >= 0);
    number("write root", userns_open("/forbidden", 0101));
    sword pid = fork_process();
    if (pid == 0) {
        userns_link(before);
        number("inherited", same(before, after));
        number("child user", call3(CALL_GETUID, 0, 0, 0));
        number("child closed", userns_open("closed", 0) >= 0);
        number("nested", call3(CALL_UNSHARE, NEW_USER, 0, 0));
        number("nested user", call3(CALL_GETUID, 0, 0, 0));
        userns_line(line, 3, 0, 1);
        userns_write("nested map", "/proc/self/uid_map", line);
        number("nested mapped", call3(CALL_GETUID, 0, 0, 0));
        userns_show("/proc/self/uid_map");
        userns_show("/proc/self/setgroups");
        leave(0);
    }
    reap(pid);
    number("still", call3(CALL_GETUID, 0, 0, 0));
    call3(CALL_UNLINKAT, (word)-100, (word) "shut/inside", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "shut", 0x200);
    call3(CALL_UNLINKAT, (word)-100, (word) "closed", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "owned", 0);
}
