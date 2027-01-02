// `/proc/<番号>/mem` の場面を引数の名前で一つ動かし、読めた中身と答えを書く (番地は書かない)。i386 と x86-64。
#include "linux.h"

#ifdef __x86_64__
enum { CALL_READ = 0, CALL_WRITE = 1, CALL_OPEN = 2, CALL_CLOSE = 3, CALL_LSEEK = 8, CALL_MPROTECT = 10, CALL_MUNMAP = 11, CALL_PREAD = 17, CALL_PWRITE = 18, CALL_READV = 19, CALL_WRITEV = 20, CALL_FORK = 57, CALL_EXECVE = 59, CALL_WAIT4 = 61, CALL_KILL = 62, CALL_PTRACE = 101 };
#else
enum { CALL_READ = 3, CALL_WRITE = 4, CALL_OPEN = 5, CALL_CLOSE = 6, CALL_LSEEK = 19, CALL_MPROTECT = 125, CALL_MUNMAP = 91, CALL_PREAD = 180, CALL_PWRITE = 181, CALL_READV = 145, CALL_WRITEV = 146, CALL_FORK = 2, CALL_EXECVE = 11, CALL_WAIT4 = 114, CALL_KILL = 37, CALL_PTRACE = 26 };
#endif
enum { RDONLY = 0, RDWR = 2, SEEK_SET = 0, SEEK_CUR = 1, SEEK_END = 2, PAGE = 4096 };
enum { TRACEME = 0, CONT = 7, SIGSTOP = 19 };

static volatile char words[16] = "hello, sake";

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

static void shown(const char *name, const char *bytes, sword count) {
    number(name, count);
    if (count > 0) {
        put(bytes, (word)count);
        put("\n", 1);
    }
}

// `/proc/<pid>/mem` を開く。
static sword opened(sword pid, int how) {
    static char path[32];
    word used = 0;
    const char *head = "/proc/";
    while (*head) path[used++] = *head++;
    if (pid == 0) {
        const char *self = "self";
        while (*self) path[used++] = *self++;
    } else {
        char digits[12];
        int count = 0;
        for (word left = (word)pid; left; left /= 10) digits[count++] = (char)('0' + left % 10);
        while (count) path[used++] = digits[--count];
    }
    const char *tail = "/mem";
    while (*tail) path[used++] = *tail++;
    path[used] = 0;
    return call3(CALL_OPEN, (word)path, (word)how, 0);
}

static sword at(sword fd, int write, void *buffer, word count, word place) {
#ifdef __x86_64__
    return call4(write ? CALL_PWRITE : CALL_PREAD, (word)fd, (word)buffer, count, place);
#else
    return call5(write ? CALL_PWRITE : CALL_PREAD, (word)fd, (word)buffer, count, place, 0);
#endif
}

static sword seek(sword fd, word offset, int whence) { return call3(CALL_LSEEK, (word)fd, offset, (word)whence); }

static char *mapped(word length) { return (char *)map(0, length, 3, 0x22, (word)-1); }

static void own(void) {
    sword fd = opened(0, RDWR);
    number("open", fd >= 0);
    static char got[32];
    number("seek", seek(fd, (word)words, SEEK_SET) == (sword)(word)words);
    shown("read", got, call3(CALL_READ, (word)fd, (word)got, 5));
    number("moved", seek(fd, 0, SEEK_CUR) - (sword)(word)words);
    shown("pread", got, at(fd, 0, got, 11, (word)words));
    number("kept", seek(fd, 0, SEEK_CUR) - (sword)(word)words);
    static char big[] = "HE";
    number("pwrite", at(fd, 1, big, 2, (word)words));
    shown("now", (const char *)words, 11);
    number("write", call3(CALL_WRITE, (word)fd, (word)big, 2));
    shown("after", (const char *)words, 11);
    number("end", seek(fd, 0, SEEK_END));

    // 権限の無いページにも読み書きできる。
    char *pages = mapped(2 * PAGE);
    pages[0] = 'r';
    call3(CALL_MPROTECT, (word)pages, PAGE, 1);
    number("read only", at(fd, 1, big, 1, (word)pages));
    shown("page", pages, 1);
    call3(CALL_MPROTECT, (word)pages, PAGE, 0);
    shown("no access", got, at(fd, 0, got, 1, (word)pages));
    // 対応の無い所は EIO で、手前までは読み書きできる。
    call3(CALL_MUNMAP, (word)pages + PAGE, PAGE, 0);
    call3(CALL_MPROTECT, (word)pages, PAGE, 3);
    number("unmapped", at(fd, 0, got, 4, (word)pages + PAGE));
    number("unmapped write", at(fd, 1, big, 2, (word)pages + PAGE));
    number("partial", at(fd, 0, got, 8, (word)pages + PAGE - 3));
    number("partial write", at(fd, 1, big, 2, (word)pages + PAGE - 1));
    number("nothing", at(fd, 0, got, 0, (word)pages + PAGE));
    number("bad buffer", at(fd, 0, (void *)16, 4, (word)words));
    number("bad source", at(fd, 1, (void *)16, 4, (word)words));

    static char first[3], second[4];
    static struct { void *at; word length; } parts[2];
    parts[0].at = first, parts[0].length = 3, parts[1].at = second, parts[1].length = 4;
    seek(fd, (word)words, SEEK_SET);
    number("readv", call3(CALL_READV, (word)fd, (word)parts, 2));
    shown("first", first, 3);
    shown("second", second, 4);
    seek(fd, (word)words, SEEK_SET);
    number("writev", call3(CALL_WRITEV, (word)fd, (word)parts, 2));
    call3(CALL_CLOSE, (word)fd, 0, 0);

    sword only = opened(0, RDONLY);
    number("read only write", at(only, 1, big, 2, (word)words));
}

static int waited(sword pid) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    number("waited", got == pid);
    number("status", status);
    return status;
}

// 追われて止まった子の空間を読み書きする。
static void child(void) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        call4(CALL_PTRACE, TRACEME, 0, 0, 0);
        words[0] = 'c';
        call3(CALL_KILL, (word)call3(SYS_getpid, 0, 0, 0), SIGSTOP, 0);
        leave(words[1] == 'X' ? 7 : 8);
    }
    waited(pid);
    sword fd = opened(pid, RDWR);
    number("open", fd >= 0);
    static char got[32];
    shown("child", got, at(fd, 0, got, 11, (word)words));
    shown("mine", (const char *)words, 11);
    char replacement = 'X';
    number("write", at(fd, 1, &replacement, 1, (word)words + 1));
    number("cont", call4(CALL_PTRACE, CONT, (word)pid, 0, 0));
    waited(pid);
    number("gone", at(fd, 0, got, 4, (word)words));
    number("gone write", at(fd, 1, &replacement, 1, (word)words));
}

// `/proc/self/auxv` は、始めのスタックの auxv の並びと同じ。
static void vector(const word *stack) {
    const word *from = stack + 1;
    while (*from) from++;
    from++;
    while (*from) from++;
    from++;
    word pairs = 0;
    while (from[pairs * 2]) pairs++;
    sword fd = call3(CALL_OPEN, (word)"/proc/self/auxv", RDONLY, 0);
    number("open", fd >= 0);
    static word got[128];
    sword read = call3(CALL_READ, (word)fd, (word)got, sizeof got);
#ifdef __x86_64__
    sword shown = (sword)((pairs + 1) * 2 * sizeof(word));
#else
    // 64 ビットのカーネルは、32 ビットの並びも 16 バイトの境に揃えた組の後ろまで見せる。
    sword shown = (sword)((pairs + (pairs & 1) + 2) * 8);
#endif
    number("length", read == shown);
    int same_words = 1;
    for (word i = 0; i < (pairs + 1) * 2; i++) same_words &= got[i] == from[i];
    for (word i = (pairs + 1) * 2; i < (word)read / sizeof(word); i++) same_words &= got[i] == 0;
    number("same", same_words);
    number("end", call3(CALL_READ, (word)fd, (word)got, sizeof got));
    number("middle", at(fd, 0, got, sizeof(word), 2 * sizeof(word)) == sizeof(word) && got[0] == from[2]);
    number("seek", seek(fd, 0, SEEK_CUR) == shown);
    number("writable", call3(CALL_OPEN, (word)"/proc/self/auxv", 1, 0));
}

// `execve` した後は、開いたままの記述子から何も読めない。
static void replaced(char *program) {
    sword fd = opened(0, RDWR);
    static char number_of[2];
    number_of[0] = (char)('0' + fd);
    static char *arguments[4];
    arguments[0] = program, arguments[1] = "after", arguments[2] = number_of;
    call3(CALL_EXECVE, (word)program, (word)arguments, 0);
    number("exec failed", 1);
}

int start(word *stack) {
    char **arguments = (char **)(stack + 1);
    const char *name = arguments[1];
    if (same(name, "own")) own();
    else if (same(name, "vector")) vector(stack);
    else if (same(name, "child")) child();
    else if (same(name, "replaced")) replaced(arguments[0]);
    else if (same(name, "after")) {
        char got[4];
        sword fd = arguments[2][0] - '0';
        number("old", at(fd, 0, got, 4, (word)words));
        number("old write", at(fd, 1, got, 4, (word)words));
        sword fresh = opened(0, RDONLY);
        number("fresh", at(fresh, 0, got, 4, (word)words));
    } else return 2;
    return 0;
}
