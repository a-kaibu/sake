// 利用者ごと・機械ごとの `/proc` の値の場面。process.c が random.h の後で取り込む。

// 改行で終わる (`newline`) か終わらない、10 進の数だけの内容か。
static int number_line(const char *text, sword length, int newline) {
    if (length < 1 + newline || (newline && text[length - 1] != '\n')) return 0;
    for (sword at = 0; at < length - newline; at++)
        if (text[at] < '0' || text[at] > '9') return 0;
    return 1;
}

static void shown_file(const char *path) {
    static char text[64];
    sword length = random_read(path, text, sizeof text, sizeof text);
    number("length", length);
    if (length > 0) put(text, (word)length);
}

static void process_values(void) {
    // (設定で値の替わる機械があるので、形と、書けないことだけ)
    static const char *const settings[] = {"/proc/sys/fs/nr_open", "/proc/sys/net/core/somaxconn", "/proc/sys/vm/swappiness"};
    static char text[64];
    for (word at = 0; at < sizeof settings / sizeof *settings; at++) {
        number("number", number_line(text, random_read(settings[at], text, sizeof text, sizeof text), 1));
        number("write", call4(CALL_OPENAT, (word)-100, (word)settings[at], 1, 0));
    }
    number("session", number_line(text, random_read("/proc/self/sessionid", text, sizeof text, sizeof text), 0));
    call3(CALL_PERSONALITY, 0, 0, 0);
    shown_file("/proc/self/personality");
    call3(CALL_PERSONALITY, 0x40000, 0, 0);
    shown_file("/proc/thread-self/personality");
    sword child = fork_process();
    if (child == 0) {
        shown_file("/proc/self/personality");
        call3(CALL_PERSONALITY, 0, 0, 0);
        shown_file("/proc/self/personality");
        leave(0);
    }
    reap(child);
    shown_file("/proc/self/personality");
    call3(CALL_PERSONALITY, 0, 0, 0);
}
