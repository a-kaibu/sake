// `/proc/<番号>/fdinfo`。caught.c が systemlistings.h の後に取り込む。所と inode の番号は機械ごとに違うので、
// 位置と旗の行と、所の行があるかを書く。

static void descriptor_line(const char *path, int fd) {
    sword got = load_listing(path);
    if (got < 0) {
        line("missing", (word)got);
        return;
    }
    sword at = 0;
    while (at < got && !begins(listing_text + at, "mnt_id:")) at++;
    call3(SYS_write, 1, (word)listing_text, (word)at);
    static unsigned status[64];
    call5(383, (word)fd, (word) "", 0x1000, 0x7ff, (word)status);
    int same_number = 0;
    for (; at + 5 < got; at++) {
        if (!begins(listing_text + at, "ino:")) continue;
        word number = 0;
        for (sword i = at + 5; i < got && listing_text[i] >= '0' && listing_text[i] <= '9'; i++) number = number * 10 + (word)(listing_text[i] - '0');
        same_number = number == status[8];
    }
    line("number of fstat", same_number);
}

static void descriptor_details(void) {
    static int ends[2];
    line("pipe", call3(42, (word)ends, 0, 0) == 0);
    sword file = call3(SYS_openat, (word)-100, (word) "/etc/passwd", 0);
    static char bytes[5];
    line("read", (word)call3(SYS_read, (word)file, (word)bytes, sizeof bytes));
    sword null = call3(SYS_openat, (word)-100, (word) "/dev/null", 02001);
    line("moved", (word)call3(SYS_fcntl, (word)file, 1030, 20));
    line("to", (word)call3(SYS_fcntl, (word)null, 0, 30));
    line("write end", (word)call3(SYS_fcntl, (word)ends[1], 0, 40));
    descriptor_line("/proc/self/fdinfo/20", 20);
    descriptor_line("/proc/self/fdinfo/30", 30);
    descriptor_line("/proc/self/fdinfo/40", 40);
    descriptor_line("/proc/self/fdinfo/99", 99);
    line("init", load_listing("/proc/1/fdinfo/0") < 0);
}
