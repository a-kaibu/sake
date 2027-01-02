// `PR_SET_VMA_ANON_NAME`: 無名の所の名前と、`/proc/self/maps` の行。

enum { NAMED_PAGE = 4096 };

static sword named(const char *what, word at, word length, const char *name) {
    sword got = six(CALL_PRCTL, 0x53564d41, 0, at, length, (word)name, 0);
    number(what, got);
    return got;
}

// `at` から `length` に掛かる行の、番地を `at` からのページで数えた形。
static void rows(const char *what, word at, word length) {
    static char all[65536];
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/self/maps", 0, 0);
    word held = 0;
    for (sword got = 1; got > 0 && held < sizeof all; held += got > 0 ? (word)got : 0) got = call3(CALL_READ, (word)fd, (word)(all + held), sizeof all - held);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    text(what);
    text("\n");
    for (word line = 0; line < held;) {
        word end = line;
        while (end < held && all[end] != '\n') end++;
        word start = 0, stop = 0, i = line;
        for (; i < end && all[i] != '-'; i++) start = start * 16 + (word)(all[i] <= '9' ? all[i] - '0' : all[i] - 'a' + 10);
        for (i++; i < end && all[i] != ' '; i++) stop = stop * 16 + (word)(all[i] <= '9' ? all[i] - '0' : all[i] - 'a' + 10);
        if (start < at + length && stop > at) {
            number(" from", (sword)((start > at ? start - at : 0) / NAMED_PAGE));
            number(" pages", (sword)(((stop < at + length ? stop : at + length) - (start > at ? start : at)) / NAMED_PAGE));
            put(all + i, 5);
            word name = i;
            while (name < end && all[name] != '[' && all[name] != '/') name++;
            put(all + name, end - name);
            text("\n");
        }
        line = end + 1;
    }
}

static void memory_names(void) {
    word length = 8 * NAMED_PAGE;
    word at = (word)six(CALL_MMAP, 0, length, 3, 0x22, (word)-1, 0);
    named("whole", at, length, "heap of php");
    rows("all", at, length);
    named("middle", at + 2 * NAMED_PAGE, NAMED_PAGE + 1, "other");
    rows("split", at, length);
    named("cleared", at + 2 * NAMED_PAGE, 2 * NAMED_PAGE, 0);
    rows("cleared", at, length);
    named("rejoined", at + 2 * NAMED_PAGE, 2 * NAMED_PAGE, "heap of php");
    rows("rejoined", at, length);
    named("empty name", at, NAMED_PAGE, "");
    named("unaligned", at + 1, NAMED_PAGE, "x");
    named("nothing", at, 0, "x");
    named("backslash", at, NAMED_PAGE, "a\\b");
    named("bracket", at, NAMED_PAGE, "a]");
    named("newline", at, NAMED_PAGE, "a\n");
    named("long", at, NAMED_PAGE, "0123456789012345678901234567890123456789012345678901234567890123456789012345678x");
    named("longest", at, NAMED_PAGE, "0123456789012345678901234567890123456789012345678901234567890123456789012345678");
    named("bad address", at, NAMED_PAGE, (const char *)1);
    number("bad option", six(CALL_PRCTL, 0x53564d41, 1, at, NAMED_PAGE, 0, 0));
    rows("names", at, length);
    six(CALL_MUNMAP, at + 4 * NAMED_PAGE, NAMED_PAGE, 0, 0, 0, 0);
    named("hole", at, length, "holed");
    rows("holed", at, length);
    sword moved = six(CALL_MREMAP, at, 2 * NAMED_PAGE, 16 * NAMED_PAGE, 1, 0, 0);
    rows("moved", (word)moved, 16 * NAMED_PAGE);
    named("one half", (word)moved, NAMED_PAGE, "half");
    number("across names", six(CALL_MREMAP, (word)moved, 2 * NAMED_PAGE, 32 * NAMED_PAGE, 1, 0, 0));
    word shared = (word)six(CALL_MMAP, 0, 2 * NAMED_PAGE, 3, 0x21, (word)-1, 0);
    named("shared", shared, NAMED_PAGE, "region");
    rows("shared", shared, 2 * NAMED_PAGE);
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/self/exe", 0, 0);
    word filed = (word)six(CALL_MMAP, 0, NAMED_PAGE, 1, 2, (word)fd, 0);
    named("file", filed, NAMED_PAGE, "x");
    named("file cleared", filed, NAMED_PAGE, 0);
}
