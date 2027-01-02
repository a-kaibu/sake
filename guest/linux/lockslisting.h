// `/proc/locks`。caught.c が descriptorinfo.h の後に取り込む。並びと inode の番号は機械ごとに違うので、
// 一つのファイルの行だけを、番号を除き、装置と inode が `statx` と合うかと取ったプロセスの別にして書く。

static word locks_statx[64];

// `text` の数を読み、`after` を数の次の字にする。
static word listed_value(const char *text, word base, const char **after) {
    word value = 0;
    for (;; text++) {
        word digit = *text >= '0' && *text <= '9' ? (word)(*text - '0') : *text >= 'a' && *text <= 'f' ? (word)(*text - 'a' + 10) : base;
        if (digit >= base) break;
        value = value * base + digit;
    }
    *after = text;
    return value;
}

// `/proc/locks` のうち `fd` のファイルの行を書き、`->` の行の数を返す。`print` が 0 なら数えるだけ。
static int locks_of(sword fd, sword child, int print) {
    call5(383, (word)fd, (word) "", 0x1000, 0x7ff, (word)locks_statx);
    const unsigned *fields = (const unsigned *)locks_statx;
    sword own = call3(20, 0, 0, 0);
    sword got = load_listing("/proc/locks");
    int waiting = 0;
    for (sword at = 0; at < got;) {
        sword end = at;
        while (end < got && listing_text[end] != '\n') end++;
        // 欄: 番号、(->)、出し方、ADVISORY、種類、pid、装置:inode、始め、終わり。
        const char *cursor = listing_text + at, *after;
        while (*cursor != ' ') cursor++;
        cursor++;
        const char *kinds = cursor;
        int arrow = begins(cursor, "-> ");
        if (arrow) cursor += 3;
        cursor += 6;
        while (*cursor == ' ') cursor++;
        cursor += 10;  // "ADVISORY  "
        while (*cursor != ' ') cursor++;
        cursor++;
        const char *pid_at = cursor;
        int unowned = *cursor == '-';
        word pid = listed_value(cursor + unowned, 10, &after);
        const char *place = after + 1;
        word major = listed_value(place, 16, &after);
        word minor = listed_value(after + 1, 16, &after);
        word inode = listed_value(after + 1, 10, &after);
        if (inode == fields[8] && major == fields[34] && minor == fields[35]) {
            waiting += arrow;
            if (print) {
                call3(SYS_write, 1, (word)kinds, (word)(pid_at - kinds));
                const char *whose = unowned ? "none" : (sword)pid == own ? "own" : (sword)pid == child ? "child" : "other";
                word length = 0;
                while (whose[length]) length++;
                call3(SYS_write, 1, (word)whose, length);
                call3(SYS_write, 1, (word)after, (word)(listing_text + end + 1 - after));
            }
        }
        at = end + 1;
    }
    return waiting;
}

static sword locked_file(char *path) {
    sword own = call3(20, 0, 0, 0);
    char *at = path;
    while (*at) at++;
    while (*--at == '0' && own) {
        *at = (char)('0' + own % 10);
        own /= 10;
    }
    return call4(SYS_openat, (word)-100, (word)path, 0102, 0600);
}

struct __attribute__((packed)) listed_range {
    short kind, whence;
    long long start, length;
    int pid;
};

static sword range_lock(sword fd, word command, short kind, long long start, long long length) {
    struct listed_range range = {kind, 0, start, length, 0};
    return call3(221, (word)fd, command, (word)&range);
}

static void lock_listing(void) {
    static char whole[] = "listed-whole-000000", ranged[] = "listed-range-000000", open[] = "listed-open-0000000";
    sword file = locked_file(whole);
    line("flock", call3(143, (word)file, 2, 0));
    sword child = call3(2, 0, 0, 0);
    if (child == 0) {
        sword again = call4(SYS_openat, (word)-100, (word)whole, 0, 0);
        call3(143, (word)again, 1, 0);
        call3(1, 0, 0, 0);
    }
    while (!locks_of(file, child, 0)) call3(158, 0, 0, 0);
    locks_of(file, child, 1);
    line("unlocked", call3(143, (word)file, 8, 0));
    call3(7, (word)child, 0, 0);
    line("after", locks_of(file, child, 1));

    sword records = locked_file(ranged);
    line("write", range_lock(records, 13, 1, 5, 10));
    child = call3(2, 0, 0, 0);
    if (child == 0) {
        range_lock(records, 14, 0, 6, 3);
        call3(1, 0, 0, 0);
    }
    while (!locks_of(records, child, 0)) call3(158, 0, 0, 0);
    locks_of(records, child, 1);
    line("unlock", range_lock(records, 13, 2, 0, 0));
    call3(7, (word)child, 0, 0);
    line("after", locks_of(records, child, 1));

    sword described = locked_file(open);
    line("open", range_lock(described, 37, 0, 100, 0));
    locks_of(described, 0, 1);
    line("write kind", range_lock(described, 37, 1, 100, 0));
    locks_of(described, 0, 1);
    call3(6, (word)described, 0, 0);
}
