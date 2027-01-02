// 機械の名前の名前空間の場面。process.c が userns.h の後に取り込む。始めの名前は機械で替わるので、
// 書いた後の名前と、始めの名前と同じかだけを書く。

static sword uts_set(word call, const char *name, word size) { return call3(call, (word)name, size, 0); }

// uname の機械の名前と領域の名前。
static void uts_show(void) {
    static char room[65 * 6];
    number("uname", call3(CALL_UNAME, (word)room, 0, 0));
    put("node [", 6);
    put(room + 65, length(room + 65));
    put("] domain [", 10);
    put(room + 65 * 5, length(room + 65 * 5));
    put("]\n", 2);
}

// uname の機械の名前を `out` へ写す。
static void uts_node(char *out) {
    static char room[65 * 6];
    call3(CALL_UNAME, (word)room, 0, 0);
    for (word at = 0; at < 65; at++) out[at] = room[65 + at];
}

// `/proc/self/ns/uts` の指す名前。
static void uts_link(char *out) {
    sword got = call4(CALL_READLINKAT, (word)-100, (word) "/proc/self/ns/uts", (word)out, 63);
    out[got > 0 ? got : 0] = 0;
}

static word uts_inode(const char *path) {
    static unsigned char status[256];
    call5(CALL_STATX, (word)-100, (word)path, 0, 0x7ff, (word)status);
    return *(u32 *)(status + 32);
}

// 記述子の名前空間への問い。開いた答えは閉じて 1 を返す。
static sword uts_ask(const char *path, word command) {
    sword fd = userns_open(path, 0);
    if (fd < 0) return fd;
    sword answer = call3(CALL_IOCTL, (word)fd, command, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    if (answer >= 0 && command != 0xB703) {
        static unsigned char status[256];
        number("owner is mine", (call5(CALL_STATX, (word)answer, (word) "", 0x1000, 0x7ff, (word)status), *(u32 *)(status + 32) == uts_inode("/proc/self/ns/user")));
        call3(CALL_CLOSE, (word)answer, 0, 0);
        return 1;
    }
    return answer;
}

// 名前の欄の長さと番地の確かめ、そして書いた名前。
static void uts_names(void) {
    number("set", uts_set(CALL_SETHOSTNAME, "newname", 7));
    uts_show();
    number("set long", uts_set(CALL_SETHOSTNAME, "x", 65));
    number("set most", uts_set(CALL_SETHOSTNAME, "0123456789012345678901234567890123456789012345678901234567890123", 64));
    uts_show();
    number("set bad", uts_set(CALL_SETHOSTNAME, (const char *)1, 3));
    number("set negative", uts_set(CALL_SETHOSTNAME, "x", (word)-1));
    number("set nul", uts_set(CALL_SETHOSTNAME, "a\0b", 3));
    uts_show();
    userns_show("/proc/sys/kernel/hostname");
    number("set empty", uts_set(CALL_SETHOSTNAME, "x", 0));
    userns_show("/proc/sys/kernel/hostname");
    number("set domain", uts_set(CALL_SETDOMAINNAME, "dd", 2));
    uts_show();
    userns_show("/proc/sys/kernel/domainname");
    userns_write("write hostname", "/proc/sys/kernel/hostname", "abc\n");
}

// 利用者の名前空間の中で、機械の名前の名前空間を作る。
static void uts_later(unsigned user) {
    static char before[64], after[64], line[64];
    number("user", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    number("set in user only", uts_set(CALL_SETHOSTNAME, "x", 1));
    number("initial owner", uts_ask("/proc/self/ns/uts", 0xB701));
    uts_link(before);
    number("uts", call3(CALL_UNSHARE, NEW_UTS, 0, 0));
    uts_link(after);
    number("same namespace", same(before, after));
    number("kind", uts_ask("/proc/self/ns/uts", 0xB703));
    number("owner", uts_ask("/proc/self/ns/uts", 0xB701));
    uts_names();
    userns_write("deny", "/proc/self/setgroups", "deny");
    userns_line(line, 0, user, 1);
    userns_write("map", "/proc/self/uid_map", line);
    userns_line(line, 0, user, 1);
    userns_write("group map", "/proc/self/gid_map", line);
    number("nested", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    number("set after nested", uts_set(CALL_SETHOSTNAME, "n", 1));
    number("uts nested", call3(CALL_UNSHARE, NEW_UTS, 0, 0));
    number("set nested", uts_set(CALL_SETHOSTNAME, "n", 1));
    uts_show();
}

// 二つを一度に作り、写した子と `clone` の子の名前を見る。
static void uts_both(void) {
    number("both", call3(CALL_UNSHARE, NEW_USER | NEW_UTS, 0, 0));
    number("set", uts_set(CALL_SETHOSTNAME, "both", 4));
    uts_show();
    sword pid = call5(CALL_CLONE, NEW_UTS | SIGCHLD, 0, 0, 0, 0);
    if (pid == 0) {
        number("unmapped clone set", uts_set(CALL_SETHOSTNAME, "kid", 3));
        uts_show();
        leave(0);
    }
    number("clone", pid < 0 ? pid : 1);
    if (pid > 0) reap(pid);
    uts_show();
    sword unmapped = call5(CALL_CLONE, NEW_USER | NEW_UTS | SIGCHLD, 0, 0, 0, 0);
    if (unmapped == 0) leave(0);
    number("unmapped clone user", unmapped < 0 ? unmapped : 1);
    if (unmapped > 0) reap(unmapped);
    pid = fork_process();
    if (pid == 0) {
        number("shared set", uts_set(CALL_SETHOSTNAME, "forked", 6));
        leave(0);
    }
    reap(pid);
    uts_show();
}

// 子を新しい名前空間に作り、親から子の名前空間を問う。
static void uts_from_parent(unsigned user) {
    static int ready[2], done[2];
    static char byte, path[64], before[65], after[65];
    uts_node(before);
    call3(CALL_PIPE, (word)ready, 0, 0);
    call3(CALL_PIPE, (word)done, 0, 0);
    sword pid = call5(CALL_CLONE, NEW_USER | NEW_UTS | SIGCHLD, 0, 0, 0, 0);
    if (pid == 0) {
        // (親が clone の答えを書くのを待つ)
        call3(CALL_READ, (word)done[0], (word)&byte, 1);
        number("set in clone", uts_set(CALL_SETHOSTNAME, "kid", 3));
        uts_show();
        call3(CALL_WRITE, (word)ready[1], (word)"r", 1);
        call3(CALL_READ, (word)done[0], (word)&byte, 1);
        leave(0);
    }
    number("clone both", pid < 0 ? pid : 1);
    if (pid < 0) return;
    call3(CALL_WRITE, (word)done[1], (word)"g", 1);
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    static const char *const names[] = {"/ns/user", "/ns/uts", 0};
    for (word which = 0; names[which]; which++) {
        word at = 0, value = (word)pid;
        char digits[16];
        int count = 0;
        for (const char *from = "/proc/"; *from;) path[at++] = *from++;
        do digits[count++] = (char)('0' + value % 10); while (value /= 10);
        while (count) path[at++] = digits[--count];
        for (const char *from = names[which]; *from;) path[at++] = *from++;
        path[at] = 0;
        number("child owner", uts_ask(path, 0xB701));
        number("child parent", uts_ask(path, 0xB702));
        sword fd = userns_open(path, 0);
        unsigned owner = 0;
        number("child owner user", call3(CALL_IOCTL, (word)fd, 0xB704, (word)&owner));
        number("made by me", owner == user);
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
    call3(CALL_WRITE, (word)done[1], (word)"d", 1);
    reap(pid);
    uts_node(after);
    number("unchanged", same(before, after));
}

static void uts(void) {
    unsigned user = (unsigned)call3(CALL_GETUID, 0, 0, 0);
    number("set", uts_set(CALL_SETHOSTNAME, "x", 1));
    number("set negative", uts_set(CALL_SETHOSTNAME, "x", (word)-1));
    number("set domain", uts_set(CALL_SETDOMAINNAME, "x", 1));
    number("uts alone", call3(CALL_UNSHARE, NEW_UTS, 0, 0));
    sword refused = call5(CALL_CLONE, NEW_UTS | SIGCHLD, 0, 0, 0, 0);
    if (refused == 0) leave(0);
    number("clone alone", refused < 0 ? refused : 1);
    if (refused > 0) reap(refused);
    uts_from_parent(user);
    for (word scene = 0; scene < 2; scene++) {
        sword pid = fork_process();
        if (pid == 0) {
            if (scene == 0) uts_later(user);
            else uts_both();
            leave(0);
        }
        reap(pid);
    }
}
