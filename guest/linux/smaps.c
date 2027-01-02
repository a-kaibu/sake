// `/proc/self/smaps` の一つの範囲を、引数の名前の場面で読んで、置いたページの量と旗を書く。i386 と x86-64。
// 本物のカーネルが ページキャッシュで数える値 (ファイルの所の量) と、カーネルの設定で替わる旗 sd は書かない。
#include "linux.h"

#ifdef __x86_64__
enum { CALL_FORK = 57, CALL_MADVISE = 28, CALL_MLOCK = 149, CALL_PIPE2 = 293, CALL_OPENAT = 257 };
#else
enum { CALL_FORK = 2, CALL_MADVISE = 219, CALL_MLOCK = 150, CALL_PIPE2 = 331, CALL_OPENAT = 295 };
#endif
enum { PROT_NONE = 0, PROT_READ = 1, PROT_WRITE = 2, MAP_SHARED = 1, MAP_PRIVATE = 2, MAP_FIXED = 0x10, MAP_ANONYMOUS = 0x20, MAP_NORESERVE = 0x4000, MAP_STACK = 0x20000 };
enum { NORMAL = 0, RANDOM = 1, SEQUENTIAL = 2, MERGEABLE = 12, UNMERGEABLE = 13, HUGEPAGE = 14, NOHUGEPAGE = 15, DONTDUMP = 16, DODUMP = 17 };
enum { PAGE = 4096, CURRENT = -100, CREATE = 0102 };

static char read_in[1 << 18];

static word parsed(const char **at) {
    word value = 0;
    for (;; (*at)++) {
        char c = **at;
        if (c >= '0' && c <= '9') value = value * 16 + (word)(c - '0');
        else if (c >= 'a' && c <= 'f') value = value * 16 + (word)(c - 'a' + 10);
        else return value;
    }
}

static int starts(const char *line, const char *word_) {
    while (*word_) if (*line++ != *word_++) return 0;
    return 1;
}

static void line_out(const char *line) {
    word length = 0;
    while (line[length] && line[length] != '\n') length++;
    put(line, length);
    put("\n", 1);
}

// 旗の行を、sd を抜いて書く。
static void flags_out(const char *line) {
    static char kept[160];
    word used = 0;
    while (*line && *line != '\n' && used < sizeof kept - 1) {
        if (line[0] == 's' && line[1] == 'd' && line[2] == ' ') line += 3;
        else kept[used++] = *line++;
    }
    kept[used++] = '\n';
    put(kept, used);
}

// `at` を含む範囲の行の権限と長さ、`amounts` なら置いた量、旗を書く。
static void show(const char *name, word at, int amounts) {
    line_out(name);
    sword file = call3(CALL_OPENAT, (word)CURRENT, (word)"/proc/self/smaps", 0);
    word length = 0;
    sword got;
    while ((got = call3(SYS_read, (word)file, (word)(read_in + length), sizeof read_in - 1 - length)) > 0) length += (word)got;
    call3(SYS_close, (word)file, 0, 0);
    read_in[length] = 0;
    int inside = 0;
    for (const char *line = read_in; *line;) {
        const char *cursor = line;
        word start = parsed(&cursor);
        if (*cursor == '-') {
            cursor++;
            word end = parsed(&cursor);
            inside = start <= at && at < end;
            if (inside) {
                put(cursor + 1, 4);
                put("\n", 1);
            }
        } else if (inside) {
            if (starts(line, "VmFlags:")) flags_out(line);
            else if (starts(line, "Size:") || (amounts && (starts(line, "Rss:") || starts(line, "Pss:") || starts(line, "Shared_Dirty:") || starts(line, "Private_Dirty:") || starts(line, "Anonymous:") || starts(line, "Locked:")))) line_out(line);
        }
        while (*line && *line != '\n') line++;
        if (*line) line++;
    }
}

// 前後を空けた `pages` ページの所を作る (前後の範囲とまとまらない)。
static word apart(word pages, word prot, word flags, word file) {
    word room = map(0, (pages + 2) * PAGE, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, (word)-1);
    return map(room + PAGE, pages * PAGE, prot, flags | MAP_FIXED, file);
}

static void written(word at, word pages) {
    for (word page = 0; page < pages; page++) *(volatile char *)(at + page * PAGE) = 1;
}

static void anonymous(void) {
    word at = apart(3, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, (word)-1);
    written(at, 3);
    show("written", at, 1);
    call3(SYS_mprotect, at, 3 * PAGE, PROT_READ);
    show("read only", at, 1);
    call3(SYS_mprotect, at, 3 * PAGE, PROT_NONE);
    show("none", at, 1);
    word untouched = apart(3, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, (word)-1);
    show("never written", untouched, 1);
    call3(SYS_mprotect, untouched, 3 * PAGE, PROT_READ | PROT_WRITE);
    show("made writable", untouched, 1);
    word unreserved = apart(2, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, (word)-1);
    written(unreserved, 2);
    show("unreserved", unreserved, 1);
    word stacked = apart(2, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_STACK, (word)-1);
    written(stacked, 2);
    show("stack flag", stacked, 1);
    word locked = apart(2, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, (word)-1);
    written(locked, 2);
    call3(CALL_MLOCK, locked, 2 * PAGE, 0);
    show("locked", locked, 1);
    int here = 0;
    show("stack", (word)&here, 0);
    show("text", (word)&show, 0);
}

static void advised(void) {
    word at = apart(6, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, (word)-1);
    static const int advices[] = { DONTDUMP, SEQUENTIAL, RANDOM, NORMAL, HUGEPAGE, NOHUGEPAGE, MERGEABLE, UNMERGEABLE, DODUMP };
    for (word i = 0; i < sizeof advices / sizeof *advices; i++) {
        call3(CALL_MADVISE, at, 2 * PAGE, (word)advices[i]);
        show("advised", at, 0);
        show("rest", at + 2 * PAGE, 0);
    }
}

static void shared(void) {
    word at = apart(2, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, (word)-1);
    int ready[2], done[2];
    call3(CALL_PIPE2, (word)ready, 0, 0);
    call3(CALL_PIPE2, (word)done, 0, 0);
    sword child = call3(CALL_FORK, 0, 0, 0);
    char byte = 0;
    if (child == 0) {
        written(at, 2);
        call3(SYS_write, (word)ready[1], (word)&byte, 1);
        call3(SYS_read, (word)done[0], (word)&byte, 1);
        leave(0);
    }
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    written(at, 2);
    show("both", at, 1);
    call3(SYS_write, (word)done[1], (word)&byte, 1);
    call4(SYS_wait4, (word)child, 0, 0, 0);
    show("alone", at, 1);
}

// 三つの持ち主が分け合うページ。`Pss` はページごとに切り捨てて足す。
static void thirds(void) {
    word at = apart(3, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, (word)-1);
    written(at, 3);
    int ready[2], done[2];
    call3(CALL_PIPE2, (word)ready, 0, 0);
    call3(CALL_PIPE2, (word)done, 0, 0);
    char byte = 0;
    sword children[2];
    for (word i = 0; i < 2; i++) {
        children[i] = call3(CALL_FORK, 0, 0, 0);
        if (children[i] == 0) {
            written(at, 3);
            call3(SYS_write, (word)ready[1], (word)&byte, 1);
            call3(SYS_read, (word)done[0], (word)&byte, 1);
            leave(0);
        }
        call3(SYS_read, (word)ready[0], (word)&byte, 1);
    }
    show("three", at, 1);
    for (word i = 0; i < 2; i++) call3(SYS_write, (word)done[1], (word)&byte, 1);
    for (word i = 0; i < 2; i++) call4(SYS_wait4, (word)children[i], 0, 0, 0);
}

static void number(const char *name, sword value) {
    char line[64];
    word used = 0;
    while (name[used]) line[used] = name[used], used++;
    line[used++] = ' ';
    word left = value < 0 ? (word)-value : (word)value;
    if (value < 0) line[used++] = '-';
    char digits[24];
    int count = 0;
    do digits[count++] = (char)('0' + left % 10); while (left /= 10);
    while (count) line[used++] = digits[--count];
    line[used++] = '\n';
    put(line, used);
}


// `path` の内容を書き出す。開けなければ誤りの番号を書く。
static void told(const char *path) {
    char got[64];
    sword file = call3(CALL_OPENAT, (word)CURRENT, (word)path, 0);
    sword length = file < 0 ? file : call3(SYS_read, (word)file, (word)got, sizeof got);
    if (length > 0) put(got, (word)length);
    else number("read", length);
    call3(SYS_close, (word)file, 0, 0);
}

static void set(const char *text, word length) {
    sword file = call3(CALL_OPENAT, (word)CURRENT, (word)"/proc/self/coredump_filter", 1);
    number("write", call3(SYS_write, (word)file, (word)text, length));
    call3(SYS_close, (word)file, 0, 0);
    told("/proc/self/coredump_filter");
}

// コアに書く範囲の選び方: 読み方と、写した子への引き継ぎと、終わった子。
static void filtered(void) {
    told("/proc/self/coredump_filter");
    static const char *texts[] = { "0x7f", "17", "017", "0xffffffff", "4294967296", "-1", "+5", " 5", "5 ", "5\n", "5\n\n", "0x", "08", "0X1F", "", "\n", "0000000000000000000000000000000000007" };
    for (word i = 0; i < sizeof texts / sizeof *texts; i++) {
        word length = 0;
        while (texts[i][length]) length++;
        set(texts[i], length);
    }
    set("3", 1);
    int ready[2], done[2];
    call3(CALL_PIPE2, (word)ready, 0, 0);
    call3(CALL_PIPE2, (word)done, 0, 0);
    char byte = 0;
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        told("/proc/self/coredump_filter");
        set("9", 1);
        call3(SYS_write, (word)ready[1], (word)&byte, 1);
        call3(SYS_read, (word)done[0], (word)&byte, 1);
        leave(0);
    }
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    told("/proc/self/coredump_filter");
    call3(SYS_write, (word)done[1], (word)&byte, 1);
    call4(SYS_wait4, (word)child, 0, 0, 0);
}

static void files(void) {
    static char bytes[PAGE * 2];
    sword writing = call4(CALL_OPENAT, (word)CURRENT, (word)"smapsfile", CREATE, 0644);
    call3(SYS_write, (word)writing, (word)bytes, sizeof bytes);
    sword reading = call3(CALL_OPENAT, (word)CURRENT, (word)"smapsfile", 0);
    show("private read", apart(2, PROT_READ, MAP_PRIVATE, (word)reading), 0);
    show("private write", apart(2, PROT_READ | PROT_WRITE, MAP_PRIVATE, (word)reading), 0);
    show("shared read-only descriptor", apart(2, PROT_READ, MAP_SHARED, (word)reading), 0);
    show("shared writable descriptor", apart(2, PROT_READ, MAP_SHARED, (word)writing), 0);
}

int start(word *stack) {
    const char *scene = (const char *)stack[2];
    drop_vdso(stack);
    if (scene[0] == 'a' && scene[1] == 'n') anonymous();
    else if (scene[0] == 'a') advised();
    else if (scene[0] == 's') shared();
    else if (scene[0] == 't') thirds();
    else if (scene[0] == 'c') filtered();
    else files();
    return 0;
}
