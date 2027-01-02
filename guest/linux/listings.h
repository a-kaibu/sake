// `/proc` の下の並びの場面。process.c が取り込む。sake は値を持つ名前だけを並べるので、その名前を、並ぶ順と種類で書く。

static void listed_names(const char *path, const char *const *known) {
    static char entries[1024];
    put(path, length(path));
    put("\n", 1);
    sword fd = call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    for (sword got; (got = call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries)) > 0;) {
        for (sword at = 0; at < got;) {
            const unsigned char *entry = (const unsigned char *)entries + at;
            const char *name = (const char *)entry + 19;
            for (const char *const *wanted = known; *wanted; wanted++) {
                if (same(name, *wanted)) {
                    number(name, entry[18]);
                    break;
                }
            }
            at += entry[16] | entry[17] << 8;
        }
    }
    number("closed", call3(CALL_CLOSE, (word)fd, 0, 0));
}

static void listings(void) {
    static const char *const process[] = {".", "..", "fd", "ns", "net", "environ", "status", "comm", "cmdline", "stat", "maps", "cwd", "root", "exe", "mounts", "mountinfo", 0};
    static const char *const network[] = {"dev", "raw", "tcp", "udp", "unix", "route", 0};
    static const char *const settings[] = {"fs", "kernel", "vm", 0};
    static const char *const kernel[] = {"cap_last_cap", "dmesg_restrict", "domainname", "hostname", "ngroups_max", "osrelease", "ostype", "tainted", "version", 0};
    static const char *const files[] = {"inotify", 0};
    static const char *const notices[] = {"max_queued_events", "max_user_instances", "max_user_watches", 0};
    static const char *const memory[] = {"overcommit_memory", 0};
    listed_names("/proc/self", process);
    listed_names("/proc/self/net", network);
    listed_names("/proc/sys", settings);
    listed_names("/proc/sys/kernel", kernel);
    listed_names("/proc/sys/fs", files);
    listed_names("/proc/sys/fs/inotify", notices);
    listed_names("/proc/sys/vm", memory);
    char overcommit[4];
    sword policy = call4(CALL_OPENAT, (word)-100, (word) "/proc/sys/vm/overcommit_memory", 0, 0);
    sword got = call3(CALL_READ, (word)policy, (word)overcommit, sizeof overcommit);
    put(overcommit, got > 0 ? (word)got : 0);
    number("closed", call3(CALL_CLOSE, (word)policy, 0, 0));
}

// `/dev/shm` は、誰でも書ける別の tmpfs。`/dev` は名前の有る無しだけを見る (並ぶ順は機械で替わる)。
static void shared_volume(void) {
    static unsigned char shared[256], devices[256];
    number("shm", call5(CALL_STATX, (word)-100, (word) "/dev/shm", 0, 0x7ff, (word)shared));
    number("devices", call5(CALL_STATX, (word)-100, (word) "/dev", 0, 0x7ff, (word)devices));
    number("mode", *(unsigned short *)(shared + 28));
    number("owner", *(unsigned *)(shared + 20));
    number("apart", *(unsigned *)(shared + 140) != *(unsigned *)(devices + 140) || *(unsigned *)(shared + 136) != *(unsigned *)(devices + 136));
    static word volume[32];
#ifndef __i386__
    number("statfs", call3(CALL_STATFS, (word) "/dev/shm", (word)volume, 0));
#else
    number("statfs", call3(CALL_STATFS, (word) "/dev/shm", 84, (word)volume));
#endif
    number("type", volume[0]);
    static char inside[] = "/dev/shm/sake-shared-000000000", outside[] = "sake-shared-000000000";
    sword own = call3(CALL_GETPID, 0, 0, 0);
    for (word at = sizeof outside - 2; own; at--, own /= 10) outside[at] = inside[at + 9] = (char)('0' + own % 10);
    sword fd = call4(CALL_OPENAT, (word)-100, (word)inside, 0101, 0600);
    number("created", fd >= 0);
    number("written", call3(CALL_WRITE, (word)fd, (word) "text", 4));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    number("moved out", call5(CALL_RENAMEAT2, (word)-100, (word)inside, (word)-100, (word)outside, 0));
    number("linked out", call5(CALL_LINKAT, (word)-100, (word)inside, (word)-100, (word)outside, 0));
    fd = call4(CALL_OPENAT, (word)-100, (word)outside, 0101, 0600);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    number("moved in", call5(CALL_RENAMEAT2, (word)-100, (word)outside, (word)-100, (word)inside, 0));
    number("linked in", call5(CALL_LINKAT, (word)-100, (word)outside, (word)-100, (word)inside, 0));
    number("removed outside", call3(SYS_unlinkat, (word)-100, (word)outside, 0));
    number("directory", call3(CALL_MKDIRAT, (word)-100, (word)outside, 0700));
    number("directory moved in", call5(CALL_RENAMEAT2, (word)-100, (word)outside, (word)-100, (word)inside, 0));
    number("removed directory", call3(SYS_unlinkat, (word)-100, (word)outside, 0x200));
    number("kept", call3(CALL_MKDIRAT, (word)-100, (word) "/dev/shm", 0700));
    number("not mine", call3(SYS_unlinkat, (word)-100, (word) "/dev/shm", 0x200));
    number("removed", call3(SYS_unlinkat, (word)-100, (word)inside, 0));
    static const char *const names[] = {"shm", "null", "zero", "full", "random", "urandom", "tty", "ptmx", "pts", "fd", "stdin", "stdout", "stderr", 0};
    static char entries[1024];
    fd = call4(CALL_OPENAT, (word)-100, (word) "/dev", 0, 0);
    word seen[16] = {0};
    for (sword got; (got = call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries)) > 0;) {
        for (sword at = 0; at < got;) {
            const unsigned char *entry = (const unsigned char *)entries + at;
            for (word i = 0; names[i]; i++) {
                if (same((const char *)entry + 19, names[i])) seen[i] = entry[18];
            }
            at += entry[16] | entry[17] << 8;
        }
    }
    call3(CALL_CLOSE, (word)fd, 0, 0);
    for (word i = 0; names[i]; i++) number(names[i], (sword)seen[i]);
}
