// 繋いだ所の名前空間の場面。process.c が pidns.h の後に取り込む。番号は機械で替わるので、比べた結果だけを書く。

enum { MOUNT_NOSUID = 2, MOUNT_NODEV = 4, MOUNT_BIND = 4096, MOUNT_REC = 16384, MOUNT_PRIVATE = 1 << 18, LAZY = 2 };

#define MOUNTS_DIRECTORY "/tmp/mounts-test"

static word mounts_stat_words[64];

static sword mounts_statx(const char *path) { return call5(CALL_STATX, (word)-100, (word)path, 0, 0x7ff, (word)mounts_stat_words); }

// 名前の指すものの置かれた装置の番号 (`statx` の `stx_dev_minor`)。
static word mounts_device(const char *path) {
    mounts_statx(path);
    return ((const unsigned int *)mounts_stat_words)[35];
}

static void mounts_there(const char *title, const char *path) {
    sword got = mounts_statx(path);
    number(title, got);
}

static void mounts_shape(const char *path) {
    mounts_statx(path);
    const unsigned int *fields = (const unsigned int *)mounts_stat_words;
    number("links", fields[4]);
    number("owner", fields[5]);
    number("mode", fields[7] & 0xffff);
}

static void mounts_make(const char *path) { call3(CALL_CLOSE, (word)userns_open(path, 0101), 0, 0); }

static sword mounts_tmpfs(const char *source, const char *target, word flags, const char *data) {
    return call5(CALL_MOUNT, (word)source, (word)target, (word)"tmpfs", flags, (word)data);
}

static sword mounts_unmount(const char *target, word flags) { return call3(CALL_UMOUNT2, (word)target, flags, 0); }

// `mountinfo` のうち、`point` の行の、置き場所の中の名前・先の名前・設定・種類・元。番号と装置は機械で替わる。
static void mounts_listed(const char *point) {
    static char room[16384];
    sword fd = userns_open("/proc/self/mountinfo", 0);
    word used = 0;
    for (sword got; used < sizeof room && (got = call3(CALL_READ, (word)fd, (word)room + used, sizeof room - used)) > 0;) used += (word)got;
    call3(CALL_CLOSE, (word)fd, 0, 0);
    for (word start = 0, at = 0; at < used; at++) {
        if (room[at] != '\n') continue;
        word field[12], ends[12], fields = 0;
        for (word from = start, to = start; to <= at && fields < 12; to++) {
            if (to == at || room[to] == ' ') {
                field[fields] = from;
                ends[fields] = to;
                fields++;
                from = to + 1;
            }
        }
        word size = length(point);
        int here = fields > 9 && ends[4] - field[4] == size;
        for (word index = 0; here && index < size; index++) here = room[field[4] + index] == point[index];
        if (here) {
            put(room + field[3], ends[5] - field[3]);
            put(" ", 1);
            put(room + field[6], ends[8] - field[6]);
            put("\n", 1);
        }
        start = at + 1;
    }
}

static void mounts_basic(void) {
    const char *at = MOUNTS_DIRECTORY;
    word outer = mounts_device("/tmp");
    number("private root", call5(CALL_MOUNT, 0, (word)"/", 0, MOUNT_REC | MOUNT_PRIVATE, 0));
    number("private directory", call5(CALL_MOUNT, 0, (word)at, 0, MOUNT_PRIVATE, 0));
    number("unknown type", call5(CALL_MOUNT, (word)"none", (word)at, (word)"nosuchfs", 0, 0));
    number("unknown option", mounts_tmpfs("none", at, 0, "nonsense"));
    number("on a file", mounts_tmpfs("none", MOUNTS_DIRECTORY "/under", 0, 0));
    number("unmounted", mounts_unmount(at, 0));
    number("unmount proc", mounts_unmount("/proc", 0));
    number("mount", mounts_tmpfs("demo disk", at, MOUNT_NOSUID | MOUNT_NODEV, 0));
    mounts_listed(at);
    mounts_there("hidden", MOUNTS_DIRECTORY "/under");
    mounts_shape(at);
    number("other device", mounts_device(at) != outer);
    mounts_make(MOUNTS_DIRECTORY "/inside");
    mounts_there("made", MOUNTS_DIRECTORY "/inside");
    mounts_there("above", MOUNTS_DIRECTORY "/..");
    number("same above", mounts_device(MOUNTS_DIRECTORY "/..") == outer);
    number("link out", call5(CALL_LINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/inside"), (word)-100, (word) "/tmp/mounts-link", 0));
    number("remove point", call3(CALL_UNLINKAT, (word)-100, (word)at, 0x200));
    number("enter", call3(CALL_CHDIR, (word)at, 0, 0));
    chroot_cwd();
    number("busy place", mounts_unmount(at, 0));
    call3(CALL_CHDIR, (word) "/", 0, 0);
    sword fd = userns_open(MOUNTS_DIRECTORY "/inside", 0);
    number("busy file", mounts_unmount(at, 0));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    number("unmount", mounts_unmount(at, 0));
    mounts_there("shown again", MOUNTS_DIRECTORY "/under");
    mounts_there("gone", MOUNTS_DIRECTORY "/inside");
    mounts_listed(at);
}

static void mounts_stacked(void) {
    const char *at = MOUNTS_DIRECTORY;
    number("first", mounts_tmpfs("one", at, 0, "mode=700"));
    mounts_shape(at);
    mounts_make(MOUNTS_DIRECTORY "/a");
    number("second", mounts_tmpfs("two", at, 0, 0));
    mounts_there("a under two", MOUNTS_DIRECTORY "/a");
    mounts_listed(at);
    number("off", mounts_unmount(at, 0));
    mounts_there("a again", MOUNTS_DIRECTORY "/a");
    number("enter", call3(CALL_CHDIR, (word)at, 0, 0));
    number("detach", mounts_unmount(at, LAZY));
    mounts_there("from inside", "a");
    mounts_there("from outside", MOUNTS_DIRECTORY "/a");
    mounts_there("under from outside", MOUNTS_DIRECTORY "/under");
    call3(CALL_CHDIR, (word) "/", 0, 0);
    mounts_listed(at);
}

static void mounts_apart(void) {
    const char *at = MOUNTS_DIRECTORY;
    number("mount", mounts_tmpfs("shared", at, 0, 0));
    sword pid = fork_process();
    if (pid == 0) {
        mounts_make(MOUNTS_DIRECTORY "/child");
        number("unshare", call3(CALL_UNSHARE, NEW_MOUNT, 0, 0));
        mounts_there("copied", MOUNTS_DIRECTORY "/child");
        number("child unmount", mounts_unmount(at, 0));
        mounts_there("child sees under", MOUNTS_DIRECTORY "/under");
        number("child mount", mounts_tmpfs("own", at, 0, 0));
        mounts_make(MOUNTS_DIRECTORY "/own");
        leave(0);
    }
    reap(pid);
    mounts_there("parent keeps", MOUNTS_DIRECTORY "/child");
    mounts_there("parent apart", MOUNTS_DIRECTORY "/own");
    number("unmount", mounts_unmount(at, 0));
}

static sword mounts_bind(const char *source, const char *target, word flags) { return call5(CALL_MOUNT, (word)source, (word)target, 0, MOUNT_BIND | flags, 0); }

static void mounts_directory(const char *path) { call3(CALL_MKDIRAT, (word)-100, (word)path, 0755); }

#define BOUND MOUNTS_DIRECTORY "/to/under"

static void mounts_bound(void) {
    const char *at = MOUNTS_DIRECTORY;
    number("mount", mounts_tmpfs("base", at, 0, 0));
    mounts_directory(MOUNTS_DIRECTORY "/from");
    mounts_directory(MOUNTS_DIRECTORY "/from/inner");
    mounts_directory(MOUNTS_DIRECTORY "/to");
    mounts_directory(BOUND);
    mounts_make(MOUNTS_DIRECTORY "/file");
    mounts_make(MOUNTS_DIRECTORY "/other");
    number("inner", mounts_tmpfs("inner", MOUNTS_DIRECTORY "/from/inner", 0, 0));
    mounts_make(MOUNTS_DIRECTORY "/from/inner/deep");
    number("no source", mounts_bind("", BOUND, 0));
    number("missing source", mounts_bind(MOUNTS_DIRECTORY "/none", BOUND, 0));
    number("file on directory", mounts_bind(MOUNTS_DIRECTORY "/file", BOUND, 0));
    number("directory on file", mounts_bind(MOUNTS_DIRECTORY "/from", MOUNTS_DIRECTORY "/file", 0));
    number("bind", mounts_bind(MOUNTS_DIRECTORY "/from", BOUND, 0));
    mounts_listed(BOUND);
    mounts_make(BOUND "/made");
    mounts_there("seen at source", MOUNTS_DIRECTORY "/from/made");
    mounts_there("inner not copied", BOUND "/inner/deep");
    number("enter", call3(CALL_CHDIR, (word)(BOUND "/inner"), 0, 0));
    chroot_cwd();
    call3(CALL_CHDIR, (word)"..", 0, 0);
    chroot_cwd();
    call3(CALL_CHDIR, (word)"..", 0, 0);
    chroot_cwd();
    number("rename out", call5(CALL_RENAMEAT2, (word)-100, (word)"under/made", (word)-100, (word)"moved", 0));
    number("remove point", call3(CALL_UNLINKAT, (word)-100, (word)"under", 0x200));
    call3(CALL_CHDIR, (word) "/", 0, 0);
    number("unbind", mounts_unmount(BOUND, 0));
    mounts_there("source keeps", MOUNTS_DIRECTORY "/from/made");
    number("recursive", mounts_bind(MOUNTS_DIRECTORY "/from", BOUND, MOUNT_REC));
    mounts_there("inner copied", BOUND "/inner/deep");
    mounts_listed(BOUND);
    mounts_listed(BOUND "/inner");
    number("busy with inner", mounts_unmount(BOUND, 0));
    number("detach", mounts_unmount(BOUND, LAZY));
    mounts_there("gone", BOUND "/made");
    mounts_there("inner stays", MOUNTS_DIRECTORY "/from/inner/deep");
    sword fd = userns_open(MOUNTS_DIRECTORY "/from", 010000000);
    static char magic[] = "/proc/self/fd/0";
    magic[sizeof magic - 2] = (char)('0' + fd);
    number("through descriptor", mounts_bind(magic, BOUND, 0));
    mounts_there("made through descriptor", BOUND "/made");
    call3(CALL_CLOSE, (word)fd, 0, 0);
    number("off", mounts_unmount(BOUND, 0));
    number("bind file", mounts_bind(MOUNTS_DIRECTORY "/file", MOUNTS_DIRECTORY "/other", 0));
    mounts_listed(MOUNTS_DIRECTORY "/other");
    number("remove file point", call3(CALL_UNLINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/other"), 0));
    number("unmount file", mounts_unmount(MOUNTS_DIRECTORY "/other", 0));
    number("unmount all", mounts_unmount(at, LAZY));
}

/* 起動のときからある /proc・/dev・/sys を写す。*/
static void mounts_volumes(void) {
    static const char at[] = MOUNTS_DIRECTORY;
    number("volumes", mounts_tmpfs("volumes", at, 0, 0));
    mounts_directory(BOUND);
    number("bind proc", mounts_bind("/proc", BOUND, MOUNT_REC));
    mounts_there("version through bind", BOUND "/version");
    number("off proc", mounts_unmount(BOUND, LAZY));
    number("bind dev alone", mounts_bind("/dev", BOUND, 0));
    number("bind dev", mounts_bind("/dev", BOUND, MOUNT_REC));
    mounts_there("null through bind", BOUND "/null");
    mounts_there("shm through bind", BOUND "/shm");
    number("off dev", mounts_unmount(BOUND, LAZY));
    number("bind sys", mounts_bind("/sys", BOUND, MOUNT_REC));
    mounts_there("cpu through bind", BOUND "/devices/system/cpu/possible");
    number("off sys", mounts_unmount(BOUND, LAZY));
    mounts_there("proc stays", "/proc/version");
    number("unmount volumes", mounts_unmount(at, LAZY));
}

/* pivot_root: 繋いだ所を名前空間の根にして、今までの根をその中に移す。*/
static word mounts_pivot(const char *to, const char *old) { return (word)call3(CALL_PIVOT_ROOT, (word)to, (word)old, 0); }

static void mounts_pivoted(void) {
    static const char at[] = MOUNTS_DIRECTORY;
    number("pivot base", mounts_tmpfs("top", at, 0, 0));
    mounts_directory(MOUNTS_DIRECTORY "/old");
    mounts_directory(MOUNTS_DIRECTORY "/proc");
    mounts_make(MOUNTS_DIRECTORY "/inside");
    mounts_make(MOUNTS_DIRECTORY "/plain");
    number("bind proc", mounts_bind("/proc", MOUNTS_DIRECTORY "/proc", MOUNT_REC));
    number("missing", (sword)mounts_pivot(MOUNTS_DIRECTORY "/none", MOUNTS_DIRECTORY "/old"));
    number("missing old", (sword)mounts_pivot(at, MOUNTS_DIRECTORY "/none"));
    number("not a directory", (sword)mounts_pivot(MOUNTS_DIRECTORY "/plain", MOUNTS_DIRECTORY "/old"));
    number("old not a directory", (sword)mounts_pivot(at, MOUNTS_DIRECTORY "/plain"));
    number("same root", (sword)mounts_pivot("/", MOUNTS_DIRECTORY "/old"));
    number("old outside", (sword)mounts_pivot(at, "/tmp"));
    number("not a mount", (sword)mounts_pivot(MOUNTS_DIRECTORY "/old", MOUNTS_DIRECTORY "/old"));
    number("enter", call3(CALL_CHDIR, (word)at, 0, 0));
    number("pivot", (sword)mounts_pivot(".", "old"));
    chroot_cwd();
    mounts_there("inside is root", "/inside");
    mounts_there("old root kept", "/old" MOUNTS_DIRECTORY "/under");
    mounts_there("proc moved along", "/proc/version");
    mounts_listed("/");
    number("detach old", mounts_unmount("/old", LAZY));
    mounts_there("old gone", "/old" MOUNTS_DIRECTORY);
    /* 新しい根の上に今の根を重ねて、すぐに外す (bwrap の最後の手順)。*/
    mounts_directory("/next");
    number("next", mounts_tmpfs("next", "/next", 0, 0));
    mounts_make("/next/deeper");
    number("enter next", call3(CALL_CHDIR, (word)"/next", 0, 0));
    number("stack", (sword)mounts_pivot(".", "."));
    number("detach stacked", mounts_unmount(".", LAZY));
    number("back to root", call3(CALL_CHDIR, (word)"/", 0, 0));
    mounts_there("deeper is root", "/deeper");
    mounts_there("former root gone", "/inside");
}

/* 読み取り専用と nosuid・nodev・noexec に付け直す。*/
enum { REMOUNT_BIND = 32 | 4096, ONLY_READ = 1, NO_SUID = 2, NO_DEVICE = 4, NO_EXEC = 8 };

static sword mounts_remount(const char *point, word flags) { return call5(CALL_MOUNT, 0, (word)point, 0, REMOUNT_BIND | flags, 0); }

static void mounts_opened(const char *title, const char *path, word flags) {
    sword fd = userns_open(path, flags);
    number(title, fd < 0 ? fd : 0);
    if (fd >= 0) call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void mounts_sealed(void) {
    static const char at[] = MOUNTS_DIRECTORY;
    number("sealed base", mounts_tmpfs("sealed", at, 0, 0));
    mounts_directory(MOUNTS_DIRECTORY "/directory");
    mounts_make(MOUNTS_DIRECTORY "/file");
    mounts_directory(MOUNTS_DIRECTORY "/devices");
    mounts_make(MOUNTS_DIRECTORY "/devices/null");
    number("bind device", mounts_bind("/dev/null", MOUNTS_DIRECTORY "/devices/null", 0));
    number("not a mount", mounts_remount(MOUNTS_DIRECTORY "/directory", ONLY_READ));
    sword writing = userns_open(MOUNTS_DIRECTORY "/file", 1);
    number("busy with a writer", mounts_remount(at, ONLY_READ));
    call3(CALL_CLOSE, (word)writing, 0, 0);
    number("read only", mounts_remount(at, ONLY_READ | NO_SUID | NO_DEVICE | NO_EXEC));
    mounts_listed(MOUNTS_DIRECTORY);
    number("make directory", call3(CALL_MKDIRAT, (word)-100, (word)(MOUNTS_DIRECTORY "/made"), 0755));
    number("make existing", call3(CALL_MKDIRAT, (word)-100, (word)(MOUNTS_DIRECTORY "/directory"), 0755));
    number("remove directory", call3(CALL_UNLINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/directory"), 0x200));
    number("remove missing", call3(CALL_UNLINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/none"), 0));
    number("remove", call3(CALL_UNLINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/file"), 0));
    number("rename", call5(CALL_RENAMEAT2, (word)-100, (word)(MOUNTS_DIRECTORY "/file"), (word)-100, (word)(MOUNTS_DIRECTORY "/moved"), 0));
    number("change mode", call3(CALL_FCHMODAT, (word)-100, (word)(MOUNTS_DIRECTORY "/file"), 0600));
    number("truncate", call3(CALL_TRUNCATE, (word)(MOUNTS_DIRECTORY "/file"), 0, 0));
    mounts_opened("open to read", MOUNTS_DIRECTORY "/file", 0);
    mounts_opened("open to write", MOUNTS_DIRECTORY "/file", 1);
    mounts_opened("open to empty", MOUNTS_DIRECTORY "/file", 01000);
    mounts_opened("create", MOUNTS_DIRECTORY "/new", 0101);
    mounts_opened("create existing", MOUNTS_DIRECTORY "/file", 0100);
    number("may write", call3(CALL_FACCESSAT, (word)-100, (word)(MOUNTS_DIRECTORY "/file"), 2));
    number("may read", call3(CALL_FACCESSAT, (word)-100, (word)(MOUNTS_DIRECTORY "/file"), 4));
    mounts_opened("device through bind", MOUNTS_DIRECTORY "/devices/null", 1);
    /* 元の /dev に付いている旗は機械で違い、外せないので、全て付ける。*/
    number("no device remount", mounts_remount(MOUNTS_DIRECTORY "/devices/null", NO_SUID | NO_DEVICE | NO_EXEC));
    mounts_opened("device without", MOUNTS_DIRECTORY "/devices/null", 1);
    number("writable again", mounts_remount(at, 0));
    mounts_listed(MOUNTS_DIRECTORY);
    number("make after", call3(CALL_MKDIRAT, (word)-100, (word)(MOUNTS_DIRECTORY "/made"), 0755));
    number("unmount sealed", mounts_unmount(at, LAZY));
}

static void mounts_inside(void) {
    sword uid = call3(CALL_GETUID, 0, 0, 0);
    sword gid = call3(CALL_GETEGID, 0, 0, 0);
    static char first[64], after[64];
    timens_link("/proc/self/ns/mnt", first);
    number("unprivileged", mounts_tmpfs("none", MOUNTS_DIRECTORY, 0, 0));
    number("no privilege", call3(CALL_UNSHARE, NEW_MOUNT, 0, 0));
    number("unshare", call3(CALL_UNSHARE, NEW_USER | NEW_MOUNT, 0, 0));
    timens_link("/proc/self/ns/mnt", after);
    number("new namespace", !same(first, after));
    userns_write("setgroups", "/proc/self/setgroups", "deny");
    static char line[64];
    userns_line(line, 0, (unsigned)uid, 1);
    userns_write("uid map", "/proc/self/uid_map", line);
    userns_line(line, 0, (unsigned)gid, 1);
    userns_write("gid map", "/proc/self/gid_map", line);
    mounts_basic();
    mounts_stacked();
    mounts_apart();
    mounts_bound();
    mounts_volumes();
    mounts_sealed();
    mounts_pivoted();
}

static void mounts_scene(void) {
    call3(CALL_MKDIRAT, (word)-100, (word)MOUNTS_DIRECTORY, 0755);
    mounts_make(MOUNTS_DIRECTORY "/under");
    sword pid = fork_process();
    if (pid == 0) {
        mounts_inside();
        leave(0);
    }
    reap(pid);
    mounts_there("outside untouched", MOUNTS_DIRECTORY "/under");
    call3(CALL_UNLINKAT, (word)-100, (word)(MOUNTS_DIRECTORY "/under"), 0);
    call3(CALL_UNLINKAT, (word)-100, (word)MOUNTS_DIRECTORY, 0x200);
}
