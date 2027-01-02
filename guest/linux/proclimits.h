// `/proc/<番号>/limits` の場面。process.c が limits.h の後で取り込む。

// 名前の欄の幅と、今の上限・上げられる上限の欄を合わせた幅。
enum { LIMIT_NAME = 26, LIMIT_VALUES = 42, LIMIT_LINES = 17 };

// `path` の上限の一覧を書く。`shown` の印の無い行は、機械で替わる値を抜いて、名前と単位の欄だけ。
static void limit_listing(const char *path, word shown) {
    static char text_read[4096];
    sword fd = call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    number("opened", fd >= 0);
    sword length = call3(CALL_READ, (word)fd, (word)text_read, sizeof text_read);
    number("again", call3(CALL_READ, (word)fd, (word)text_read + length, sizeof text_read - (word)length));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    sword start = 0;
    for (word line = 0; line < LIMIT_LINES && start < length; line++) {
        sword end = start;
        while (end < length && text_read[end] != '\n') end++;
        // (見出しは資源の番号 -1 の行)
        if (line == 0 || (shown >> (line - 1) & 1)) put(text_read + start, (word)(end - start + 1));
        else {
            put(text_read + start, LIMIT_NAME);
            put(text_read + start + LIMIT_NAME + LIMIT_VALUES, (word)(end - start) + 1 - LIMIT_NAME - LIMIT_VALUES);
        }
        start = end + 1;
    }
    number("all read", start == length);
}

// 守らせている資源の上限を決まった値にして、一覧を読む。子は継ぎ、終わって受け取られていない子にも残る。
static void process_limits(void) {
    static const struct { word resource; unsigned long long soft, hard; } wanted[] = {
        {0, 1000, 2000}, {1, 1u << 20, 1u << 21}, {2, 1u << 28, 1u << 29}, {3, 1u << 22, 1u << 23}, {4, 0, 0},
        {6, 500, 600}, {7, 64, 128}, {8, 4096, 8192}, {9, 1u << 29, 1u << 30},
    };
    word shown = 0;
    for (word at = 0; at < sizeof wanted / sizeof *wanted; at++) {
        number("set", set_limit(wanted[at].resource, wanted[at].soft, wanted[at].hard));
        shown |= 1ul << wanted[at].resource;
    }
    limit_listing("/proc/self/limits", shown);
    int ready[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        number("lowered", set_limit(7, 32, 128));
        limit_listing("/proc/thread-self/limits", shown);
        leave(0);
    }
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
    // (子が終わって記述子が閉じるまで待つ。受け取る前の子の一覧を読む)
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    static char path[40];
    word length = 0;
    for (const char *at = "/proc/"; *at; at++) path[length++] = *at;
    word digits = 1;
    for (word rest = (word)child; rest >= 10; rest /= 10) digits *= 10;
    for (; digits; digits /= 10) path[length++] = (char)('0' + (word)child / digits % 10);
    for (const char *at = "/limits"; *at; at++) path[length++] = *at;
    path[length] = 0;
    pause_for(50);
    limit_listing(path, shown);
    reap(child);
    number("gone", call4(CALL_OPENAT, (word)-100, (word)path, 0, 0));
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
}
