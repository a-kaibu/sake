// `/proc/sys/kernel` の System V IPC の上限。caught.c が systemtree.h の後に取り込む。

static void ipc_limits(void) {
    static const char *const names[] = {"/proc/sys/kernel/msgmni", "/proc/sys/kernel/msgmax", "/proc/sys/kernel/msgmnb", "/proc/sys/kernel/shmmni",
                                        "/proc/sys/kernel/shmmax", "/proc/sys/kernel/shmall", "/proc/sys/kernel/sem"};
    for (int i = 0; i < 7; i++) {
        sword got = load_listing(names[i]);
        if (got > 0) call3(SYS_write, 1, (word)listing_text, (word)got);
        line("write", (word)call3(SYS_openat, (word)-100, (word)names[i], 1));
    }
}
