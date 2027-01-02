// `/dev/kmsg` と syslog(2)。caught.c が archprctl.h の後に取り込む。`dmesg_restrict` が 1 の機械では、
// 特権の無い利用者はカーネルの記録を読めない。

static void kernel_log(void) {
    static word status[64];
    for (word flags = 0; flags < 3; flags++) line("open", (word)call3(SYS_openat, (word)-100, (word) "/dev/kmsg", flags));
    line("path", call3(SYS_openat, (word)-100, (word) "/dev/kmsg", 010000000) >= 0);
    line("statx", (word)call5(383, (word)-100, (word) "/dev/kmsg", 0, 0x7ff, (word)status));
    const unsigned *fields = (const unsigned *)status;
    line("mode", fields[7] & 0xffff);
    line("major", fields[32]);
    line("minor", fields[33]);
    line("read all", (word)call3(103, 3, 0, 0));
    line("size", (word)call3(103, 10, 0, 0));
}
