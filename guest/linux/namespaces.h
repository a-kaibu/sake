// `/proc/<番号>/ns` の場面。process.c が取り込む。番号は機械で替わる (ネットワークと繋いだ所) ので、
// 種類の名前と、番号どうしが合うことを書く。

#ifdef __aarch64__
enum { CALL_UTIMES = 88, CALL_TRUNCATE = 45, CALL_FACCESSAT = 48, CALL_GETEUID = 175, CALL_RENAMEAT = 38, CALL_FCHMOD_AT = 53 };
#elif defined(__x86_64__)
enum { CALL_UTIMES = 280, CALL_TRUNCATE = 76, CALL_FACCESSAT = 269, CALL_GETEUID = 107, CALL_RENAMEAT = 264, CALL_FCHMOD_AT = 268 };
#else
enum { CALL_UTIMES = 320, CALL_TRUNCATE = 92, CALL_FACCESSAT = 307, CALL_GETEUID = 201, CALL_RENAMEAT = 302, CALL_FCHMOD_AT = 306 };
#endif

static unsigned char namespace_status[256];

// statx の欄。
static word statx_of(int fd, const char *path, word flags) {
    number("statx", call5(CALL_STATX, (word)fd, (word)path, flags, 0x7ff, (word)namespace_status));
    number("kind", *(unsigned short *)(namespace_status + 28));
    number("links", *(unsigned *)(namespace_status + 16));
    number("owned", *(unsigned *)(namespace_status + 20) == (unsigned)call3(CALL_GETEUID, 0, 0, 0));
    number("root", *(unsigned *)(namespace_status + 20) == 0 && *(unsigned *)(namespace_status + 24) == 0);
    number("size", *(unsigned *)(namespace_status + 40));
    number("held", *(unsigned *)(namespace_status + 48));
    number("block", *(unsigned *)(namespace_status + 4));
    return *(u32 *)(namespace_status + 32);
}

// `word:[番号]` の頭を書き、番号を返す。
static word named_number(const char *title, const char *path) {
    static char room[64];
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)room, sizeof room - 1);
    if (got < 0) {
        number(title, got);
        return 0;
    }
    word at = 0, value = 0;
    while (at < (word)got && room[at] != ':') at++;
    put(title, length(title));
    put(" ", 1);
    put(room, at + 2);
    put("\n", 1);
    for (at += 2; at < (word)got && room[at] >= '0' && room[at] <= '9'; at++) value = value * 10 + (word)(room[at] - '0');
    number("closed", at + 1 == (word)got && room[at] == ']');
    return value;
}

static const char *const namespace_names[] = {"net", "uts", "ipc", "pid", "pid_for_children", "user", "mnt", "cgroup", "time", "time_for_children", 0};

static void namespace_path(char *out, const char *directory, const char *name) {
    while (*directory) *out++ = *directory++;
    while (*name) *out++ = *name++;
    *out = 0;
}

// 開き方ごとの結果。
static void namespace_opens(const char *path) {
    static const struct { const char *name; word flags; } ways[] = {{"read", 0}, {"write", 1}, {"both", 2}, {"nofollow", PATH_NOFOLLOW}, {"path", PATH_ONLY}, {"path nofollow", PATH_ONLY | PATH_NOFOLLOW}, {"directory", PATH_DIRECTORY}, {"truncate", 01000}, {"create", 0100}, {"exclusive", 0300}};
    for (word at = 0; at < sizeof ways / sizeof *ways; at++) {
        sword fd = opened_as(path, (sword)ways[at].flags);
        number(ways[at].name, fd < 0 ? fd : 0);
        if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
    }
}

static void namespace_descriptor(sword fd, word number_of) {
    static char room[256];
    number("descriptor", named_number("held", "/proc/self/fd/3") == number_of);
    number("same number", statx_of((int)fd, "", 0x1000) == number_of);
    number("status", call3(CALL_FCNTL, (word)fd, 3, 0) & 3);
    number("closes", call3(CALL_FCNTL, (word)fd, 1, 0));
    number("read", call3(CALL_READ, (word)fd, (word)room, 8));
    number("read nothing", call3(CALL_READ, (word)fd, (word)room, 0));
    number("write", call3(CALL_WRITE, (word)fd, (word)room, 1));
    number("seek", call3(CALL_LSEEK, (word)fd, 0, 1));
    number("seek to", call3(CALL_LSEEK, (word)fd, 5, 0));
    number("read at", six(CALL_PREAD, (word)fd, (word)room, 4, 0, 0, 0));
    number("entries", call3(CALL_GETDENTS, (word)fd, (word)room, sizeof room));
    number("sync", call3(CALL_FSYNC, (word)fd, 0, 0));
    number("shrink", call3(CALL_FTRUNCATE, (word)fd, 0, 0));
    number("map", six(CALL_MMAP, 0, 4096, 1, 2, (word)fd, 0));
    number("waiting", call3(CALL_IOCTL, (word)fd, 0x541B, (word)room));
    number("terminal", call3(CALL_IOCTL, (word)fd, 0x5401, (word)room));
    number("unknown", call3(CALL_IOCTL, (word)fd, 0xB7FF, (word)room));
    number("attributes", call3(CALL_FLISTXATTR, (word)fd, (word)room, sizeof room));
    number("attribute", call4(CALL_FGETXATTR, (word)fd, (word) "user.a", (word)room, sizeof room));
    number("set attribute", call5(CALL_FSETXATTR, (word)fd, (word) "user.a", (word) "1", 1, 0));
    number("mode", call3(CALL_FCHMOD, (word)fd, 0600, 0));
    number("owner", call3(CALL_FCHOWN, (word)fd, (word)-1, (word)-1));
    sword poll = call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    static u32 event[4] = {1, 0, 0, 0};
    number("watched", call4(CALL_EPOLL_CTL, (word)poll, 1, (word)fd, (word)event));
    call3(CALL_CLOSE, (word)poll, 0, 0);
    static word volume[32];
#ifndef __i386__
    number("volume", call3(CALL_FSTATFS, (word)fd, (word)volume, 0));
#else
    number("volume", call3(CALL_FSTATFS, (word)fd, 84, (word)volume));
#endif
    number("type", volume[0]);
    number("block size", volume[1]);
    number("blocks", volume[2]);
}

// 持ち主と種類の問い。開いた持ち主の名前空間は閉じる。
static void namespace_questions(const char *name) {
    static char path[64];
    namespace_path(path, "/proc/self/ns/", name);
    put(name, length(name));
    put("\n", 1);
    sword fd = opened_as(path, 0);
    number("kind", call3(CALL_IOCTL, (word)fd, 0xB703, 0));
    sword owner = call3(CALL_IOCTL, (word)fd, 0xB701, 0);
    number("owner", owner < 0 ? owner : 0);
    if (owner >= 0) {
        number("owner closes", call3(CALL_FCNTL, (word)owner, 1, 0));
        static char held[64] = "/proc/self/fd/0";
        held[14] = (char)('0' + owner);
        number("owner is user", named_number("owner", held) == named_number("user", "/proc/self/ns/user"));
        call3(CALL_CLOSE, (word)owner, 0, 0);
    }
    sword parent = call3(CALL_IOCTL, (word)fd, 0xB702, 0);
    number("parent", parent < 0 ? parent : 0);
    static u32 user = 12345;
    number("owner user", call3(CALL_IOCTL, (word)fd, 0xB704, (word)&user));
    number("user", user);
    number("owner user nowhere", call3(CALL_IOCTL, (word)fd, 0xB704, 16));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void namespaces(void) {
    static const char *const known[] = {".", "..", "net", "uts", "ipc", "pid", "pid_for_children", "user", "mnt", "cgroup", "time", "time_for_children", 0};
    listed_names("/proc/self/ns", known);
    statx_of(-100, "/proc/self/ns", 0);
    word proc_device = *(u32 *)(namespace_status + 140);
    static char path[64], room[64];
    word numbers[10];
    for (int i = 0; namespace_names[i]; i++) {
        namespace_path(path, "/proc/self/ns/", namespace_names[i]);
        numbers[i] = named_number(namespace_names[i], path);
        statx_of(-100, path, 0x100);
        number("same number", statx_of(-100, path, 0) == numbers[i]);
        number("apart", *(u32 *)(namespace_status + 140) != proc_device);
    }
    number("one pid", numbers[3] == numbers[4]);
    number("one time", numbers[8] == numbers[9]);
    number("distinct", numbers[1] != numbers[2] && numbers[5] != numbers[6]);
    sword pid = fork_process();
    if (pid == 0) {
        int shared = 1;
        for (int i = 0; namespace_names[i]; i++) {
            namespace_path(path, "/proc/self/ns/", namespace_names[i]);
            static char mine[64];
            sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)mine, sizeof mine);
            static char other[64];
            static char target[64];
            proc_path(target, call3(CALL_GETPPID, 0, 0, 0), "/ns/");
            word end = length(target);
            for (word j = 0; namespace_names[i][j]; j++) target[end++] = namespace_names[i][j];
            target[end] = 0;
            shared &= got == call4(CALL_READLINKAT, (word)-100, (word)target, (word)other, sizeof other);
            for (sword j = 0; j < got; j++) shared &= mine[j] == other[j];
        }
        number("shared", shared);
        leave(0);
    }
    reap(pid);
    const char *uts = "/proc/self/ns/uts";
    namespace_opens(uts);
    sword fd = opened_as(uts, 0);
    number("opened", fd);
    namespace_descriptor(fd, numbers[1]);
    sword again = opened_as("/proc/self/fd/3", 0);
    number("again", again);
    number("still", named_number("again", "/proc/self/fd/4") == numbers[1]);
    call3(CALL_CLOSE, (word)again, 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    static const struct { const char *name; word want; } wants[] = {{"may read", 4}, {"may write", 2}, {"may run", 1}};
    for (word at = 0; at < 3; at++) number(wants[at].name, call4(CALL_FACCESSAT, (word)-100, (word)uts, wants[at].want, 0));
    number("shrink name", call3(CALL_TRUNCATE, (word)uts, 0, 0));
    number("times", call4(CALL_UTIMES, (word)-100, (word)uts, 0, 0));
    number("attribute name", call4(CALL_GETXATTR, (word)uts, (word) "user.a", (word)room, sizeof room));
    number("attribute names", call3(CALL_LISTXATTR, (word)uts, (word)room, sizeof room));
    number("set attribute name", call5(CALL_SETXATTR, (word)uts, (word) "user.a", (word) "1", 1, 0));
    number("mode name", call4(CALL_FCHMODAT, (word)-100, (word)uts, 0600, 0));
    number("owner name", call5(CALL_FCHOWNAT, (word)-100, (word)uts, (word)-1, (word)-1, 0));
    number("remove", call3(CALL_UNLINKAT, (word)-100, (word)uts, 0));
    number("directory inside", call3(CALL_MKDIRAT, (word)-100, (word) "/proc/self/ns/x", 0700));
    number("missing", opened_as("/proc/self/ns/x", 0));
    number("under", opened_as("/proc/self/ns/uts/x", 0));
    number("slash", opened_as("/proc/self/ns/uts/", 0));
    number("rename", call4(CALL_RENAMEAT, (word)-100, (word)uts, (word)-100, (word) "/proc/self/ns/y"));
    number("symlink inside", call3(CALL_SYMLINKAT, (word) "a", (word)-100, (word) "/proc/self/ns/z"));
    number("create inside", opened_as("/proc/self/ns/zz", 0101));
    static const char *arguments[] = {"ns", 0};
    number("run", call3(CALL_EXECVE, (word)uts, (word)arguments, (word)arguments + 1));
    static const char *const asked[] = {"cgroup", "ipc", "mnt", "net", "pid", "time", "user", "uts", 0};
    for (int i = 0; asked[i]; i++) namespace_questions(asked[i]);
}
