// inotify の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_NOTIFY_INIT1 = 26, CALL_NOTIFY_ADD = 27, CALL_NOTIFY_REMOVE = 28, CALL_RENAMEAT2 = 276, CALL_UTIMENSAT = 88 };
#elif defined(__x86_64__)
enum { CALL_NOTIFY_INIT1 = 294, CALL_NOTIFY_ADD = 254, CALL_NOTIFY_REMOVE = 255, CALL_RENAMEAT2 = 316, CALL_UTIMENSAT = 280, CALL_NOTIFY_INIT = 253 };
#else
enum { CALL_NOTIFY_INIT = 291, CALL_NOTIFY_ADD = 292, CALL_NOTIFY_REMOVE = 293, CALL_NOTIFY_INIT1 = 332, CALL_RENAMEAT2 = 353, CALL_UTIMENSAT = 412 };
#endif

enum { NOTIFY_ALL = 0xfff, NOTIFY_ATTRIB = 4, NOTIFY_MODIFY = 2, NOTIFY_OPEN = 0x20, NOTIFY_ONLY_DIRECTORY = 0x1000000, NOTIFY_NO_FOLLOW = 0x2000000, NOTIFY_EXCLUDE_UNLINKED = 0x4000000, NOTIFY_CREATE_ONLY = 0x10000000, NOTIFY_ADD_BITS = 0x20000000, NOTIFY_ONCE = 0x80000000u, NOTIFY_NONBLOCK = 04000, NOTIFY_BYTES_WAITING = 0x541B };

// inotify_event。
struct notify_record {
    int watch;
    unsigned int mask, cookie, length;
};

static union {
    struct notify_record align;
    char bytes[4096];
} notices;

// 届いた知らせを全て読んで書く。cookie は、直前のものと同じかだけを書く。
static void notified(const char *step, int queue) {
    static unsigned int last_cookie;
    number(step, queue >= 0);
    sword waiting = -1;
    int queued = 0;
    waiting = call3(CALL_IOCTL, (word)queue, NOTIFY_BYTES_WAITING, (word)&queued);
    number("waiting", waiting < 0 ? waiting : queued);
    for (;;) {
        sword got = call3(CALL_READ, (word)queue, (word)notices.bytes, sizeof notices.bytes);
        if (got <= 0) {
            number("end", got);
            return;
        }
        for (sword at = 0; at < got;) {
            const struct notify_record *record = (const struct notify_record *)(notices.bytes + at);
            number("watch", record->watch);
            number("mask", record->mask);
            number("length", record->length);
            if (record->cookie) number("same cookie", record->cookie == last_cookie);
            last_cookie = record->cookie;
            if (record->length) {
                const char *name = notices.bytes + at + sizeof *record;
                word used = 0;
                while (name[used]) used++;
                put(name, used);
                put("\n", 1);
            }
            at += (sword)(sizeof *record + record->length);
        }
    }
}

static sword watch_of(int queue, const char *path, word mask) { return call3(CALL_NOTIFY_ADD, (word)queue, (word)path, mask); }
static sword unwatch(int queue, sword watch) { return call3(CALL_NOTIFY_REMOVE, (word)queue, (word)watch, 0); }
static sword opened(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, flags, 0600); }
static void closed(sword fd) { call3(CALL_CLOSE, (word)fd, 0, 0); }
static sword renamed(const char *from, const char *to) { return call5(CALL_RENAMEAT2, (word)-100, (word)from, (word)-100, (word)to, 0); }
static sword removed(const char *path, int directory) { return call3(SYS_unlinkat, (word)-100, (word)path, directory ? 0x200 : 0); }

static void notify_errors(int queue) {
    number("flags", call3(CALL_NOTIFY_INIT1, 1, 0, 0));
    number("no mask", watch_of(queue, ".", 0));
    number("unknown mask", watch_of(queue, ".", 0x1000));
    number("absent", watch_of(queue, "absent", NOTIFY_ALL));
    number("not directory", watch_of(queue, "plain", NOTIFY_ALL | NOTIFY_ONLY_DIRECTORY));
    number("not a queue", watch_of(1, ".", NOTIFY_ALL));
    number("closed", watch_of(99, ".", NOTIFY_ALL));
    number("mask first", watch_of(99, (const char *)1, 0));
    number("bad path", watch_of(queue, (const char *)1, NOTIFY_ALL));
    number("both", watch_of(queue, ".", NOTIFY_ALL | NOTIFY_CREATE_ONLY | NOTIFY_ADD_BITS));
    number("unknown watch", unwatch(queue, 1000));
    number("remove not a queue", unwatch(1, 1));
    number("remove closed", unwatch(99, 1));
    number("write", call3(CALL_WRITE, (word)queue, (word) "x", 1));
    number("seek", call3(SYS_lseek, (word)queue, 0, 0));
    number("positioned", call5(CALL_PREAD, (word)queue, (word)notices.bytes, 16, 0, 0));
    number("empty", call3(CALL_READ, (word)queue, (word)notices.bytes, 0));
    number("status", call3(CALL_FCNTL, (word)queue, 3, 0) & 04003);
    number("descriptor", call3(CALL_FCNTL, (word)queue, 1, 0));
    static char link[32];
    char path[] = "/proc/self/fd/0";
    path[sizeof path - 2] = (char)('0' + queue);
    number("link", call4(CALL_READLINKAT, (word)-100, (word)path, (word)link, sizeof link - 1));
    put(link, 19);
    put("\n", 1);
}

static void notify_directory(int queue) {
    number("directory watch", watch_of(queue, ".", NOTIFY_ALL));
    number("again", watch_of(queue, ".", NOTIFY_ALL));
    number("exists", watch_of(queue, ".", NOTIFY_ALL | NOTIFY_CREATE_ONLY));
    sword fd = opened("plain", 0101);
    notified("created", queue);
    call3(CALL_WRITE, (word)fd, (word) "text", 4);
    call3(CALL_WRITE, (word)fd, (word) "text", 4);
    call3(CALL_WRITE, (word)fd, (word) "", 0);
    notified("written twice", queue);
    number("file watch", watch_of(queue, "plain", NOTIFY_ALL));
    call3(CALL_WRITE, (word)fd, (word) "x", 1);
    call3(CALL_FTRUNCATE, (word)fd, 2, 0);
    notified("changed", queue);
    sword copy = call3(CALL_DUP3, (word)fd, 40, 0);
    closed(fd);
    notified("one of two closed", queue);
    closed(copy);
    notified("last closed", queue);
    fd = opened("plain", 0);
    call3(CALL_READ, (word)fd, (word)notices.bytes, 16);
    call3(CALL_READ, (word)fd, (word)notices.bytes, 16);
    closed(fd);
    notified("read", queue);
    closed(opened("plain", PATH_ONLY));
    notified("path only", queue);
    call3(CALL_FCHMODAT, (word)-100, (word) "plain", 0600);
    notified("mode", queue);
    call4(CALL_UTIMENSAT, (word)-100, (word) "plain", 0, 0);
    notified("touched", queue);
    closed(opened("plain", 01001));
    notified("emptied", queue);
    number("linked", call5(CALL_LINKAT, (word)-100, (word) "plain", (word)-100, (word) "second", 0));
    notified("link", queue);
    number("rename same", renamed("plain", "second"));
    notified("same file", queue);
    removed("second", 0);
    notified("one name gone", queue);
    number("renamed", renamed("plain", "moved"));
    notified("moved", queue);
    closed(opened("target", 0101));
    number("target watch", watch_of(queue, "target", NOTIFY_ALL));
    notified("target", queue);
    number("over", renamed("moved", "target"));
    notified("replaced", queue);
    number("made", call3(CALL_MKDIRAT, (word)-100, (word) "inner", 0700));
    number("symbolic", call3(CALL_SYMLINKAT, (word) "target", (word)-100, (word) "pointer"));
    number("fifo", call4(CALL_MKNODAT, (word)-100, (word) "queue", 010600, 0));
    notified("made", queue);
    sword inner = opened("inner", 0);
    static char entries[512];
    while (call3(CALL_GETDENTS, (word)inner, (word)entries, sizeof entries) > 0) {}
    closed(inner);
    notified("listed", queue);
    number("inner watch", watch_of(queue, "inner", NOTIFY_ALL));
    number("removed directory", removed("inner", 1));
    notified("directory gone", queue);
    removed("pointer", 0);
    removed("queue", 0);
    removed("target", 0);
    notified("emptied directory", queue);
}

static void notify_unlinked(int queue) {
    sword whole = watch_of(queue, ".", NOTIFY_ALL);
    sword fd = opened("held", 0101);
    sword own = watch_of(queue, "held", NOTIFY_ALL);
    number("watches", own == whole + 1);
    removed("held", 0);
    notified("unlinked", queue);
    call3(CALL_WRITE, (word)fd, (word) "text", 4);
    notified("written unlinked", queue);
    closed(fd);
    notified("released", queue);
    watch_of(queue, ".", NOTIFY_ALL | NOTIFY_EXCLUDE_UNLINKED);
    fd = opened("held", 0101);
    removed("held", 0);
    call3(CALL_WRITE, (word)fd, (word) "text", 4);
    closed(fd);
    notified("excluded", queue);
    number("unwatched", unwatch(queue, whole));
    notified("ignored", queue);
}

static void notify_options(int queue) {
    closed(opened("plain", 0101));
    sword once = watch_of(queue, "plain", NOTIFY_ALL | NOTIFY_ONCE);
    closed(opened("plain", 0));
    notified("once", queue);
    sword kept = watch_of(queue, "plain", NOTIFY_ATTRIB);
    number("new watch", kept != once);
    watch_of(queue, "plain", NOTIFY_MODIFY | NOTIFY_ADD_BITS);
    sword fd = opened("plain", 1);
    call3(CALL_WRITE, (word)fd, (word) "x", 1);
    call3(CALL_FCHMODAT, (word)-100, (word) "plain", 0600);
    notified("added bits", queue);
    watch_of(queue, "plain", NOTIFY_OPEN);
    call3(CALL_WRITE, (word)fd, (word) "x", 1);
    closed(fd);
    closed(opened("plain", 0));
    notified("replaced bits", queue);
    unwatch(queue, kept);
    call3(CALL_SYMLINKAT, (word) "plain", (word)-100, (word) "pointer");
    sword followed = watch_of(queue, "plain", NOTIFY_ALL);
    number("follows", watch_of(queue, "pointer", NOTIFY_ALL) == followed);
    sword unfollowed = watch_of(queue, "pointer", NOTIFY_ALL | NOTIFY_NO_FOLLOW);
    number("link itself", unfollowed != followed);
    notified("options", queue);
    number("small", (watch_of(queue, ".", NOTIFY_ALL), closed(opened("plain", 0)), call3(CALL_READ, (word)queue, (word)notices.bytes, 8)));
    number("ready", readable(queue, 0));
    notified("rest", queue);
    number("quiet", readable(queue, 0));
    removed("pointer", 0);
    removed("plain", 0);
    notified("cleared", queue);
}

#include "inotify_mapped.h"

static void inotify(void) {
    static word volume[32];
#ifndef __i386__
    call3(CALL_STATFS, (word) ".", (word)volume, 0);
#else
    call3(CALL_STATFS, (word) ".", 84, (word)volume);
#endif
    if (volume[0] != 0x01021994) call3(SYS_chdir, (word) "/dev/shm", 0, 0);
    static char name[] = "sake-inotify-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof name - 2; own; at--, own /= 10) name[at] = (char)('0' + own % 10);
    call3(CALL_MKDIRAT, (word)-100, (word)name, 0700);
    number("inside", call3(SYS_chdir, (word)name, 0, 0));
#ifndef __aarch64__
    int plain_queue = (int)call3(CALL_NOTIFY_INIT, 0, 0, 0);
    number("plain queue", plain_queue >= 0 && !(call3(CALL_FCNTL, (word)plain_queue, 3, 0) & NOTIFY_NONBLOCK));
    closed(plain_queue);
#endif
    int queue = (int)call3(CALL_NOTIFY_INIT1, NOTIFY_NONBLOCK, 0, 0);
    notify_errors(queue);
    notify_directory(queue);
    closed(queue);
    queue = (int)call3(CALL_NOTIFY_INIT1, NOTIFY_NONBLOCK, 0, 0);
    notify_unlinked(queue);
    closed(queue);
    queue = (int)call3(CALL_NOTIFY_INIT1, NOTIFY_NONBLOCK | 02000000, 0, 0);
    number("close on exec", call3(CALL_FCNTL, (word)queue, 1, 0));
    notify_options(queue);
    closed(queue);
    queue = (int)call3(CALL_NOTIFY_INIT1, NOTIFY_NONBLOCK | 02000000, 0, 0);
    notify_mappings(queue);
    notify_programs(queue);
    closed(queue);
    call3(SYS_chdir, (word) "..", 0, 0);
    number("cleaned", removed(name, 1));
}
