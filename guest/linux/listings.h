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
    static const char *const process[] = {".", "..", "fd", "net", "environ", "status", "comm", "cmdline", "stat", "maps", "cwd", "root", "exe", "mounts", "mountinfo", 0};
    static const char *const network[] = {"dev", "raw", "tcp", "udp", "unix", "route", 0};
    static const char *const settings[] = {"fs", "kernel", 0};
    static const char *const kernel[] = {"dmesg_restrict", "domainname", "hostname", "ngroups_max", "osrelease", "ostype", "tainted", "version", 0};
    static const char *const files[] = {"inotify", 0};
    static const char *const notices[] = {"max_queued_events", "max_user_instances", "max_user_watches", 0};
    listed_names("/proc/self", process);
    listed_names("/proc/self/net", network);
    listed_names("/proc/sys", settings);
    listed_names("/proc/sys/kernel", kernel);
    listed_names("/proc/sys/fs", files);
    listed_names("/proc/sys/fs/inotify", notices);
}
