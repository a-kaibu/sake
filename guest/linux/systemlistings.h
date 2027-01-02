// `/proc/sysvipc` の一覧と `/proc/vmstat`。caught.c が processfiles.h の後に取り込む。番号や時刻は機械ごとに違うので、
// 欄の右端の位置と、作ったときに決めた値だけを書く。

static char listing_text[8192];

// 欄を `from` から一つ読む。欄の終わりの次の位置を返し、行の終わりなら -1。
static sword listing_field(sword from, sword got, word *value) {
    sword at = from;
    while (at < got && listing_text[at] == ' ') at++;
    if (at >= got || listing_text[at] == '\n') return -1;
    *value = 0;
    for (; at < got && listing_text[at] != ' ' && listing_text[at] != '\n'; at++) {
        if (listing_text[at] >= '0' && listing_text[at] <= '9') *value = *value * 10 + (word)(listing_text[at] - '0');
    }
    return at;
}

static sword load_listing(const char *path) {
    sword fd = call3(SYS_openat, (word)-100, (word)path, 0);
    if (fd < 0) return fd;
    sword got = 0, part;
    while (got < (sword)sizeof listing_text && (part = call3(SYS_read, (word)fd, (word)(listing_text + got), sizeof listing_text - (word)got)) > 0) got += part;
    call3(SYS_close, (word)fd, 0, 0);
    return got;
}

// 番号 `id` の行の、欄の右端と、`shown` の欄の値を書く。見出しはそのまま書く。
static void listing_line(const char *path, word id, int shown, int also) {
    sword got = load_listing(path);
    sword first = 0;
    while (first < got && listing_text[first] != '\n') first++;
    call3(SYS_write, 1, (word)listing_text, (word)first + 1);
    for (sword start = first + 1; start < got;) {
        word value = 0;
        sword at = listing_field(start, got, &value);
        if (at >= 0) at = listing_field(at, got, &value);
        int mine = at >= 0 && value == id;
        sword end = start;
        while (end < got && listing_text[end] != '\n') end++;
        if (mine) {
            int number = 0;
            for (sword from = start; (at = listing_field(from, got, &value)) >= 0; from = at, number++) {
                line("column ends", (word)(at - start));
                if (number == 2 || number == shown || number == also) line("value", value);
            }
        }
        start = end + 1;
    }
}

static void system_listings(void) {
    sword segment = call3(395, 0, 5000, 01000 | 0640);
    sword set = call3(393, 0, 3, 01000 | 0600);
    sword queue = call3(399, 0, 01000 | 0620, 0);
    line("made", segment >= 0 && set >= 0 && queue >= 0);
    listing_line("/proc/sysvipc/shm", (word)segment, 3, 6);
    listing_line("/proc/sysvipc/sem", (word)set, 3, 3);
    listing_line("/proc/sysvipc/msg", (word)queue, 3, 4);
    call3(396, (word)segment, 0, 0);
    call4(394, (word)set, 0, 0, 0);
    call3(402, (word)queue, 0, 0);
    sword got = load_listing("/proc/vmstat");
    int free_pages = 0, swapped = 0;
    for (sword at = 0; at + 8 < got; at++) {
        if (begins(listing_text + at, "nr_free_pages ")) free_pages = 1;
        if (begins(listing_text + at, "pswpout ")) swapped = 1;
    }
    line("free pages", free_pages);
    line("swap count", swapped);
}
