// `/sys`。caught.c が kernellog.h の後に取り込む。CPU の数は機械ごとに違うので、数に依らないものだけを書く。

static void system_value(const char *path) {
    static word status[64];
    line("stat", (word)call5(383, (word)-100, (word)path, 0, 0x7ff, (word)status));
    const unsigned *fields = (const unsigned *)status;
    line("mode", fields[7] & 0xffff);
    line("size", fields[10]);
    line("write", (word)call3(SYS_openat, (word)-100, (word)path, 1));
    sword got = load_listing(path);
    if (got > 0) call3(SYS_write, 1, (word)listing_text, (word)got);
}

static void system_tree(void) {
    system_value("/sys/devices/system/cpu/cpu0/topology/core_id");
    system_value("/sys/devices/system/cpu/cpu0/topology/physical_package_id");
    system_value("/sys/devices/system/cpu/cpu0/topology/thread_siblings_list");
    system_value("/sys/devices/system/cpu/offline");
    system_value("/sys/kernel/cpu_byteorder");
    static word status[64];
    static const char *const directories[] = {"/sys", "/sys/devices/system/cpu"};
    for (int i = 0; i < 2; i++) {
        line("stat", (word)call5(383, (word)-100, (word)directories[i], 0, 0x7ff, (word)status));
        line("mode", ((const unsigned *)status)[7] & 0xffff);
        line("size", ((const unsigned *)status)[10]);
    }
    static unsigned volume[32];
    line("statfs", (word)call3(99, (word) "/sys/devices", (word)volume, 0));
    line("magic", volume[0]);
    line("blocks", volume[2]);
    line("missing", (word)call3(SYS_openat, (word)-100, (word) "/sys/devices/system/cpu/cpufreq-none", 0));
    // lscpu の探る、x86 の機械に無い名前と、在る `/proc/bus`。
    static const char *const probed[] = {"/proc/sysinfo", "/proc/device-tree", "/proc/iSeries", "/proc/bus"};
    for (int i = 0; i < 4; i++) line("probed", (word)call5(383, (word)-100, (word)probed[i], 0, 0x7ff, (word)status));
}
