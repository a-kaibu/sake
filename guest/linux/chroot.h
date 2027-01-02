// `chroot` の場面。process.c が ipcns.h の後に取り込む。利用者の名前空間の権限で根を替える。

#ifdef __aarch64__
enum { CALL_GETCWD = 17 };
#elif defined(__x86_64__)
enum { CALL_GETCWD = 79 };
#else
enum { CALL_GETCWD = 183 };
#endif

static void chroot_cwd(void) {
    static char out[256];
    sword got = call3(CALL_GETCWD, (word)out, sizeof out, 0);
    number("cwd", got);
    if (got > 0) {
        put(out, length(out));
        put("\n", 1);
    }
}

static void chroot_open(const char *title, const char *path) {
    sword fd = userns_open(path, 0);
    number(title, fd < 0 ? fd : 0);
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void chroot_inside(void) {
    number("missing", call3(CALL_CHROOT, (word) "/tmp/chroot-test/none", 0, 0));
    number("file", call3(CALL_CHROOT, (word) "/tmp/chroot-test/jail/inside", 0, 0));
    number("unprivileged", call3(CALL_CHROOT, (word) "/tmp/chroot-test/jail", 0, 0));
    number("user", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    number("enter", call3(CALL_CHDIR, (word) "/tmp/chroot-test", 0, 0));
    number("chroot", call3(CALL_CHROOT, (word) "jail", 0, 0));
    chroot_cwd();
    chroot_open("outside by name", "/tmp/chroot-test/secret");
    chroot_open("inside", "/inside");
    chroot_open("up at root", "/../../inside");
    chroot_open("link out", "/out");
    chroot_open("from outside", "secret");
    chroot_open("up from outside", "../chroot-test/secret");
    number("inside root", call3(CALL_CHDIR, (word) "/", 0, 0));
    chroot_cwd();
    chroot_open("up from root", "..");
    chroot_open("secret from root", "../secret");
    number("no user", call3(CALL_UNSHARE, NEW_USER, 0, 0));
    sword refused = call5(CALL_CLONE, NEW_USER | SIGCHLD, 0, 0, 0, 0);
    if (refused == 0) leave(0);
    number("no user clone", refused < 0 ? refused : 1);
    sword pid = fork_process();
    if (pid == 0) {
        chroot_open("child inside", "/inside");
        chroot_cwd();
        number("child again", call3(CALL_CHROOT, (word) "/sub", 0, 0));
        chroot_open("child lost", "/inside");
        chroot_cwd();
        leave(0);
    }
    reap(pid);
    chroot_open("parent keeps", "/inside");
}

static void chroot_scene(void) {
    call3(CALL_MKDIRAT, (word)-100, (word) "/tmp/chroot-test", 0700);
    call3(CALL_MKDIRAT, (word)-100, (word) "/tmp/chroot-test/jail", 0700);
    call3(CALL_MKDIRAT, (word)-100, (word) "/tmp/chroot-test/jail/sub", 0700);
    call3(CALL_CLOSE, (word)userns_open("/tmp/chroot-test/secret", 0101), 0, 0);
    call3(CALL_CLOSE, (word)userns_open("/tmp/chroot-test/jail/inside", 0101), 0, 0);
    call3(CALL_SYMLINKAT, (word) "../secret", (word)-100, (word) "/tmp/chroot-test/jail/out");
    sword pid = fork_process();
    if (pid == 0) {
        chroot_inside();
        leave(0);
    }
    reap(pid);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test/jail/out", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test/jail/inside", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test/secret", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test/jail/sub", 0x200);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test/jail", 0x200);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/chroot-test", 0x200);
}
