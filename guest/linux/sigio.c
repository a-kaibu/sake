// `O_ASYNC` の知らせの場面を引数の名前で一つ動かし、届いたシグナルと fcntl の答えを書く。i386 と x86-64。
// シグナルは止めて signalfd で読むので、番号と si_code と si_band と si_fd が CPU によらず同じ並びで分かる。
#include "linux.h"

#ifdef __x86_64__
enum { CALL_READ = 0, CALL_WRITE = 1, CALL_CLOSE = 3, CALL_IOCTL = 16, CALL_DUP = 32, CALL_GETPID = 39, CALL_FORK = 57, CALL_WAIT4 = 61, CALL_FCNTL = 72, CALL_SIGPROCMASK = 14, CALL_GETPGRP = 111, CALL_SIGNALFD4 = 289, CALL_PIPE2 = 293 };
#else
enum { CALL_READ = 3, CALL_WRITE = 4, CALL_CLOSE = 6, CALL_IOCTL = 54, CALL_DUP = 41, CALL_GETPID = 20, CALL_FORK = 2, CALL_WAIT4 = 114, CALL_FCNTL = 221, CALL_SIGPROCMASK = 175, CALL_GETPGRP = 65, CALL_SIGNALFD4 = 327, CALL_PIPE2 = 331 };
#endif
enum { F_GETFL = 3, F_SETFL = 4, F_SETOWN = 8, F_GETOWN = 9, F_SETSIG = 10, F_GETSIG = 11, F_SETOWN_EX = 15, F_GETOWN_EX = 16 };
enum { O_NONBLOCK = 04000, O_ASYNC = 020000, FIOASYNC = 0x5452 };
enum { SIGIO = 29, REAL = 40 };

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

static sword control(sword fd, int command, word value) { return call3(CALL_FCNTL, (word)fd, (word)command, value); }

static sword arriving;

// 止めておいて、届いた知らせを読めるようにする。
static void watch(void) {
    unsigned long long held = 1ULL << (SIGIO - 1) | 1ULL << (REAL - 1);
    call4(CALL_SIGPROCMASK, 0, (word)&held, 0, 8);
    arriving = call4(CALL_SIGNALFD4, (word)-1, (word)&held, 8, O_NONBLOCK);
}

// 届いている知らせを一つずつ、番号・si_code・si_band・si_fd が `fd` かで書く。
static void arrived(const char *name, sword fd) {
    static int record[32];
    number(name, 0);
    while (call3(CALL_READ, (word)arriving, (word)record, sizeof record) == (sword)sizeof record) {
        number("signal", record[0]);
        number("code", record[2]);
        number("band", record[7]);
        number("fd", record[2] > 0 && record[2] < 7 ? record[5] == (int)fd : record[5]);
    }
}

static void armed(sword fd, int signal) {
    control(fd, F_SETOWN, (word)call3(CALL_GETPID, 0, 0, 0));
    control(fd, F_SETSIG, (word)signal);
    control(fd, F_SETFL, O_ASYNC | O_NONBLOCK);
}

static void pipes(void) {
    watch();
    int ends[2];
    static char bytes[4096];
    call3(CALL_PIPE2, (word)ends, 0, 0);
    armed(ends[0], REAL);
    number("flags", control(ends[0], F_GETFL, 0) & O_ASYNC);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 0);
    arrived("empty write", ends[0]);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("two writes", ends[0]);
    call3(CALL_READ, (word)ends[0], (word)bytes, 2);
    arrived("own read", ends[0]);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    arrived("writer closed", ends[0]);

    call3(CALL_PIPE2, (word)ends, 0, 0);
    armed(ends[1], REAL);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 100);
    arrived("own write", ends[1]);
    call3(CALL_READ, (word)ends[0], (word)bytes, 10);
    arrived("partial read", ends[1]);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    arrived("reader closed", ends[1]);

    call3(CALL_PIPE2, (word)ends, 0, 0);
    armed(ends[0], 0);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("default signal", ends[0]);
    sword copy = call3(CALL_DUP, (word)ends[0], 0, 0);
    control(ends[0], F_SETSIG, SIGIO);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("closed descriptor", ends[0]);
    control(copy, F_SETFL, 0);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("flag off", copy);
    control(copy, F_SETFL, O_ASYNC);
    control(copy, F_SETOWN, 0);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("no owner", copy);

    call3(CALL_PIPE2, (word)ends, 0, 0);
    armed(ends[0], REAL);
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
        leave(0);
    }
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
    arrived("from child", ends[0]);

    int on = 1;
    call3(CALL_PIPE2, (word)ends, 0, 0);
    control(ends[0], F_SETOWN, (word)call3(CALL_GETPID, 0, 0, 0));
    number("fioasync", call3(CALL_IOCTL, (word)ends[0], FIOASYNC, (word)&on));
    number("flags", control(ends[0], F_GETFL, 0) & O_ASYNC);
    call3(CALL_WRITE, (word)ends[1], (word)bytes, 1);
    arrived("fioasync write", ends[0]);
}

static void owners(void) {
    int ends[2];
    call3(CALL_PIPE2, (word)ends, 0, 0);
    sword fd = ends[0];
    sword self = call3(CALL_GETPID, 0, 0, 0);
    sword group = call3(CALL_GETPGRP, 0, 0, 0);
    struct { int type, pid; } record = { 9, 9 };
    number("getsig", control(fd, F_GETSIG, 0));
    number("setsig 65", control(fd, F_SETSIG, 65));
    number("setsig -1", control(fd, F_SETSIG, (word)-1));
    number("setsig 64", control(fd, F_SETSIG, 64));
    number("getsig", control(fd, F_GETSIG, 0));
    number("get exact", control(fd, F_GETOWN_EX, (word)&record));
    number("type", record.type);
    number("pid", record.pid);
    static const int types[] = { 3, 7, 1, 1, 0 };
    static const int numbers[] = { 0, 0, -5, 99999999, 0 };
    for (int i = 0; i < 5; i++) {
        record.type = types[i];
        record.pid = i == 4 ? (int)self : numbers[i];
        number("set exact", control(fd, F_SETOWN_EX, (word)&record));
    }
    number("owner", control(fd, F_GETOWN, 0) == self);
    record.type = 2;
    record.pid = (int)group;
    number("set group", control(fd, F_SETOWN_EX, (word)&record));
    number("owner", control(fd, F_GETOWN, 0) == -group);
    control(fd, F_GETOWN_EX, (word)&record);
    number("type", record.type);
    number("pid", record.pid == group);
    number("set owner", control(fd, F_SETOWN, (word)self));
    control(fd, F_GETOWN_EX, (word)&record);
    number("type", record.type);
    number("pid", record.pid == self);
    number("cleared", control(fd, F_SETOWN, 0));
    control(fd, F_GETOWN_EX, (word)&record);
    number("type", record.type);
    number("pid", record.pid);
    number("smallest", control(fd, F_SETOWN, (word)(unsigned)0x80000000));
    number("missing", control(fd, F_SETOWN, 99999999));
    number("missing group", control(fd, F_SETOWN, (word)-99999999));
    number("init", control(fd, F_SETOWN, 1));
}

int start(word *stack) {
    const char *scene = (const char *)stack[2];
    if (scene[0] == 'p') pipes();
    else owners();
    return 0;
}
