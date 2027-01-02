// 名前の無いファイル (`O_TMPFILE`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { OPEN_TEMPORARY = 020000000 | 040000 };
#elif defined(__x86_64__)
enum { OPEN_TEMPORARY = 020000000 | 0200000 };
#else
enum { OPEN_TEMPORARY = 020000000 | 0200000 };
#endif

static sword tried_open(const char *path, word flags, word mode) {
    sword fd = call4(CALL_OPENAT, (word)-100, (word)path, flags, mode);
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
    return fd >= 0 ? 0 : fd;
}

static void looks(const char *name, sword fd) {
    static unsigned char answer[256];
    call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)answer);
    put(name, length(name));
    put("\n", 1);
    number("links", answer[16]);
    number("mode", answer[28] | answer[29] << 8);
    number("size", answer[40]);
}

static void unnamed_files(void) {
    static char directory[] = "tmp-000000000", name[] = "tmp-000000000/kept", descriptor[] = "/proc/self/fd/0", inside[] = "tmp-000000000/file";
    static char target[128];
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof directory - 2; own; at--, own /= 10) directory[at] = name[at] = inside[at] = (char)('0' + own % 10);
    call3(CALL_MKDIRAT, (word)-100, (word)directory, 0755);
    call3(CALL_UMASK, 027, 0, 0);

    number("read only", tried_open(directory, OPEN_TEMPORARY, 0600));
    number("create", tried_open(directory, OPEN_TEMPORARY | 0100 | 1, 0600));
    number("missing", tried_open("tmp-none", OPEN_TEMPORARY | 1, 0600));
    number("half", tried_open(directory, 020000000 | 1, 0600));
    number("file", tried_open(inside, 0100 | 1, 0600));
    number("not a directory", tried_open(inside, OPEN_TEMPORARY | 1, 0600));
    call3(CALL_UNLINKAT, (word)-100, (word)inside, 0);
    number("truncating", tried_open(directory, OPEN_TEMPORARY | 01000 | 2, 0600));

    sword fd = call4(CALL_OPENAT, (word)-100, (word)directory, OPEN_TEMPORARY | 2, 0666);
    number("open", fd >= 0);
    descriptor[sizeof descriptor - 2] = (char)('0' + fd);
    looks("new", fd);
    number("write", call3(CALL_WRITE, (word)fd, (word) "hello", 5));
    call3(CALL_LSEEK, (word)fd, 0, 0);
    number("read", call3(CALL_READ, (word)fd, (word)target, sizeof target));
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0) & ~0100000);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)descriptor, (word)target, sizeof target);
    // 名前の中の番号は実行ごとに違う。
    sword slash = got;
    while (slash > 0 && target[slash - 1] != '/') slash--;
    put(target + slash, 1);
    put("\n", 1);
    put(target + got - 10, 10);
    put("\n", 1);
    number("by descriptor", call5(CALL_LINKAT, (word)fd, (word) "", (word)-100, (word)name, 0x1000));
    looks("named", fd);
    number("again", call5(CALL_LINKAT, (word)-100, (word)descriptor, (word)-100, (word)inside, 0x400));
    looks("twice", fd);
    call3(CALL_UNLINKAT, (word)-100, (word)inside, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)name, 0);
    number("after removal", call5(CALL_LINKAT, (word)-100, (word)descriptor, (word)-100, (word)name, 0x400));
    call3(CALL_CLOSE, (word)fd, 0, 0);

    fd = call4(CALL_OPENAT, (word)-100, (word)directory, OPEN_TEMPORARY | 0200 | 1, 0600);
    descriptor[sizeof descriptor - 2] = (char)('0' + fd);
    number("sealed", call5(CALL_LINKAT, (word)-100, (word)descriptor, (word)-100, (word)name, 0x400));
    number("sealed by descriptor", call5(CALL_LINKAT, (word)fd, (word) "", (word)-100, (word)name, 0x1000));
    number("emptied", call3(CALL_UNLINKAT, (word)-100, (word)directory, 0x200));
    number("into removed", call5(CALL_LINKAT, (word)-100, (word)descriptor, (word)-100, (word)name, 0x400));
    number("write after", call3(CALL_WRITE, (word)fd, (word) "x", 1));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}
