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

// 保護の鍵 (pkeys)。番号は arm64 が 288 から、x86-64 が 329 から、i386 が 380 から (mprotect・alloc・free の順)。
#ifdef __aarch64__
enum { CALL_PKEY_MPROTECT = 288 };
#elif defined(__x86_64__)
enum { CALL_PKEY_MPROTECT = 329 };
#else
enum { CALL_PKEY_MPROTECT = 380 };
#endif

static void protection_keys(void) {
    sword got = six(CALL_PKEY_MPROTECT + 1, 0, 0, 0, 0, 0, 0);
    number("alloc", got);
    number("alloc flags", six(CALL_PKEY_MPROTECT + 1, 1, 0, 0, 0, 0, 0));
    number("alloc rights", six(CALL_PKEY_MPROTECT + 1, 0, 4, 0, 0, 0, 0));
    number("free", six(CALL_PKEY_MPROTECT + 2, 1, 0, 0, 0, 0, 0));
    number("free none", six(CALL_PKEY_MPROTECT + 2, (word)-1, 0, 0, 0, 0, 0));
    word at = (word)six(CALL_MMAP, 0, NAMED_PAGE, 3, 0x22, (word)-1, 0);
    number("no key", six(CALL_PKEY_MPROTECT, at, NAMED_PAGE, 1, (word)-1, 0, 0));
    rows("read only", at, NAMED_PAGE);
    number("unheld key", six(CALL_PKEY_MPROTECT, at, NAMED_PAGE, 3, 1, 0, 0));
    number("unaligned", six(CALL_PKEY_MPROTECT, at + 1, NAMED_PAGE, 3, 1, 0, 0));
    number("nothing", six(CALL_PKEY_MPROTECT, at, 0, 3, 1, 0, 0));
    number("unmapped", six(CALL_PKEY_MPROTECT, 0x1000, NAMED_PAGE, 3, (word)-1, 0, 0));
    rows("unchanged", at, NAMED_PAGE);
}

// `MADV_DONTFORK`・`MADV_DOFORK`・`MADV_WIPEONFORK`・`MADV_KEEPONFORK`。

static void fork_advise(const char *what, word at, word length, int advice) { number(what, six(CALL_MADVISE, at, length, (word)advice, 0, 0, 0)); }

// `at` から `length` に掛かる範囲の `VmFlags` の行。カーネルの設定で替わる旗 sd は書かない。
static void vm_flags(word at, word length) {
    static char all[262144];
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/self/smaps", 0, 0);
    word held = 0;
    for (sword got = 1; got > 0 && held < sizeof all; held += got > 0 ? (word)got : 0) got = call3(CALL_READ, (word)fd, (word)(all + held), sizeof all - held);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    int within = 0;
    for (word line = 0; line < held;) {
        word end = line;
        while (end < held && all[end] != '\n') end++;
        word start = 0, i = line;
        for (; i < end && ((all[i] >= '0' && all[i] <= '9') || (all[i] >= 'a' && all[i] <= 'f')); i++) start = start * 16 + (word)(all[i] <= '9' ? all[i] - '0' : all[i] - 'a' + 10);
        if (i < end && all[i] == '-') within = start >= at && start < at + length;
        else if (within && all[line] == 'V') {
            word from = line;
            for (word k = line; k + 3 <= end; k++)
                if (all[k] == 's' && all[k + 1] == 'd' && all[k + 2] == ' ') {
                    put(all + from, k - from);
                    from = k + 3;
                }
            put(all + from, end + 1 - from);
        }
        line = end + 1;
    }
}

static void seen_in_child(word at) {
    sword child = fork_process();
    if (child == 0) {
        volatile char *bytes = (volatile char *)at;
        number("kept", bytes[0]);
        number("skipped is there", six(CALL_MADVISE, at + NAMED_PAGE, NAMED_PAGE, 0, 0, 0, 0));
        number("wiped", bytes[2 * NAMED_PAGE]);
        number("restored", bytes[3 * NAMED_PAGE]);
        rows("child", at, 4 * NAMED_PAGE);
        bytes[2 * NAMED_PAGE] = 5;
        sword grandchild = fork_process();
        if (grandchild == 0) {
            number("wiped again", bytes[2 * NAMED_PAGE]);
            leave(0);
        }
        int status = 0;
        wait_for(grandchild, &status, 0);
        leave(0);
    }
    int status = 0;
    wait_for(child, &status, 0);
    number("status", status);
}

static void fork_advices(void) {
    word at = (word)six(CALL_MMAP, 0, 4 * NAMED_PAGE, 3, 0x22, (word)-1, 0);
    for (word page = 0; page < 4; page++) ((volatile char *)at)[page * NAMED_PAGE] = (char)(page + 1);
    fork_advise("dont fork", at + NAMED_PAGE, NAMED_PAGE, 10);
    fork_advise("wipe", at + 2 * NAMED_PAGE, NAMED_PAGE, 18);
    fork_advise("dont fork", at + 3 * NAMED_PAGE, NAMED_PAGE, 10);
    fork_advise("do fork", at + 3 * NAMED_PAGE, NAMED_PAGE, 11);
    rows("parent", at, 4 * NAMED_PAGE);
    vm_flags(at, 4 * NAMED_PAGE);
    seen_in_child(at);
    number("parent wiped", ((volatile char *)at)[2 * NAMED_PAGE]);
    fork_advise("keep", at + 2 * NAMED_PAGE, NAMED_PAGE, 19);
    rows("kept", at, 4 * NAMED_PAGE);
    seen_in_child(at);
    word shared = (word)six(CALL_MMAP, 0, NAMED_PAGE, 3, 0x21, (word)-1, 0);
    fork_advise("wipe shared", shared, NAMED_PAGE, 18);
    fork_advise("keep shared", shared, NAMED_PAGE, 19);
    fork_advise("dont fork shared", shared, NAMED_PAGE, 10);
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/self/exe", 0, 0);
    word filed = (word)six(CALL_MMAP, 0, NAMED_PAGE, 1, 2, (word)fd, 0);
    fork_advise("wipe file", filed, NAMED_PAGE, 18);
    fork_advise("dont fork nothing", 0x1000, NAMED_PAGE, 10);
}
