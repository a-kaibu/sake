// `O_ASYNC` の知らせの場面を引数の名前で一つ動かし、届いたシグナルと fcntl の答えを書く。i386 と x86-64。
// シグナルは止めて signalfd で読むので、番号と si_code と si_band と si_fd が CPU によらず同じ並びで分かる。
#include "linux.h"

#ifdef __x86_64__
enum { CALL_READ = 0, CALL_WRITE = 1, CALL_CLOSE = 3, CALL_IOCTL = 16, CALL_DUP = 32, CALL_GETPID = 39, CALL_FORK = 57, CALL_WAIT4 = 61, CALL_FCNTL = 72, CALL_SIGPROCMASK = 14, CALL_GETPGRP = 111, CALL_SIGNALFD4 = 289, CALL_PIPE2 = 293,
    CALL_SOCKET = 41, CALL_CONNECT = 42, CALL_ACCEPT4 = 288, CALL_SENDTO = 44, CALL_RECVFROM = 45, CALL_SHUTDOWN = 48, CALL_BIND = 49, CALL_LISTEN = 50, CALL_GETSOCKNAME = 51, CALL_SOCKETPAIR = 53, CALL_NANOSLEEP = 35 };
#else
enum { CALL_READ = 3, CALL_WRITE = 4, CALL_CLOSE = 6, CALL_IOCTL = 54, CALL_DUP = 41, CALL_GETPID = 20, CALL_FORK = 2, CALL_WAIT4 = 114, CALL_FCNTL = 221, CALL_SIGPROCMASK = 175, CALL_GETPGRP = 65, CALL_SIGNALFD4 = 327, CALL_PIPE2 = 331,
    CALL_SOCKET = 359, CALL_CONNECT = 362, CALL_ACCEPT4 = 364, CALL_SENDTO = 369, CALL_RECVFROM = 371, CALL_SHUTDOWN = 373, CALL_BIND = 361, CALL_LISTEN = 363, CALL_GETSOCKNAME = 367, CALL_SOCKETPAIR = 360, CALL_NANOSLEEP = 162 };
#endif
enum { F_GETFL = 3, F_SETFL = 4, F_SETOWN = 8, F_GETOWN = 9, F_SETSIG = 10, F_GETSIG = 11, F_SETOWN_EX = 15, F_GETOWN_EX = 16 };
enum { O_NONBLOCK = 04000, O_ASYNC = 020000, FIOASYNC = 0x5452 };
enum { SIGIO = 29, REAL = 40 };
enum { AF_UNIX = 1, AF_INET = 2, STREAM = 1, DGRAM = 2, SHUT_RD = 0, SHUT_WR = 1, SHUT_RDWR = 2, DONTWAIT = 0x40, NOSIGNAL = 0x4000 };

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

struct address { unsigned short family, port; unsigned host; unsigned long long zero; };

static char payload[65536];

static sword socket_of(int family, int type) { return call3(CALL_SOCKET, (word)family, (word)type, 0); }
static void shut(sword fd, int how) { call3(CALL_SHUTDOWN, (word)fd, (word)how, 0); }
static sword send(sword fd, word length) { return call5(CALL_SENDTO, (word)fd, (word)payload, length, DONTWAIT | NOSIGNAL, 0); }
static void finish(sword fd) { call3(CALL_CLOSE, (word)fd, 0, 0); }

static void pause_briefly(void) {
#ifdef __x86_64__
    long long span[2] = { 0, 50000000 };
#else
    long span[2] = { 0, 50000000 };
#endif
    call3(CALL_NANOSLEEP, (word)span, 0, 0);
}

static void local(void) {
    watch();
    int ends[2];
    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    armed(ends[0], REAL);
    send(ends[1], 1);
    send(ends[1], 1);
    arrived("stream data", ends[0]);
    call5(CALL_RECVFROM, (word)ends[0], (word)payload, 2, DONTWAIT, 0);
    send(ends[0], 1);
    arrived("own read and send", ends[0]);
    shut(ends[1], SHUT_WR);
    arrived("peer stops writing", ends[0]);
    shut(ends[0], SHUT_WR);
    arrived("own shutdown", ends[0]);
    finish(ends[1]);
    arrived("peer closed", ends[0]);

    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    armed(ends[0], REAL);
    shut(ends[1], SHUT_RDWR);
    arrived("peer stops both", ends[0]);

    call4(CALL_SOCKETPAIR, AF_UNIX, DGRAM, 0, (word)ends);
    armed(ends[0], REAL);
    send(ends[1], 1);
    arrived("datagram", ends[0]);
    finish(ends[1]);
    arrived("datagram peer closed", ends[0]);

    // 読んで待つ間に届いたものは知らせない
    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    armed(ends[0], REAL);
    control(ends[0], F_SETFL, O_ASYNC);
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        pause_briefly();
        send(ends[1], 1);
        leave(0);
    }
    number("read", call3(CALL_READ, (word)ends[0], (word)payload, 1));
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
    arrived("while reading", ends[0]);
}

// ソケットの送り先は ioctl でも決めて読める。
static void socket_owners(void) {
    int ends[2];
    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    sword fd = ends[0];
    int self = (int)call3(CALL_GETPID, 0, 0, 0);
    int group = (int)call3(CALL_GETPGRP, 0, 0, 0);
    static const int commands[] = { 0x8901, 0x8902 };
    static const int reading[] = { 0x8903, 0x8904 };
    for (int i = 0; i < 2; i++) {
        int wanted = self, got = 99;
        number("set", call3(CALL_IOCTL, (word)fd, (word)commands[i], (word)&wanted));
        number("get", call3(CALL_IOCTL, (word)fd, (word)reading[i], (word)&got));
        number("self", got == self);
        number("fcntl", control(fd, F_GETOWN, 0) == self);
        wanted = -group;
        number("set group", call3(CALL_IOCTL, (word)fd, (word)commands[i], (word)&wanted));
        call3(CALL_IOCTL, (word)fd, (word)reading[i], (word)&got);
        number("group", got == -group);
        wanted = 99999999;
        number("missing", call3(CALL_IOCTL, (word)fd, (word)commands[i], (word)&wanted));
        number("bad address", call3(CALL_IOCTL, (word)fd, (word)commands[i], 0));
        number("bad output", call3(CALL_IOCTL, (word)fd, (word)reading[i], 0));
    }
    int on = 1;
    armed(fd, REAL);
    number("fioasync on", call3(CALL_IOCTL, (word)fd, FIOASYNC, (word)&on));
    on = 0;
    number("fioasync off", call3(CALL_IOCTL, (word)fd, FIOASYNC, (word)&on));
    number("flags", control(fd, F_GETFL, 0) & O_ASYNC);
}

// 待ち受けるソケットと、その番地。
static sword listening(struct address *to) {
    sword server = socket_of(AF_INET, STREAM);
    struct address any = { AF_INET, 0, 0x0100007f, 0 };
    word length = sizeof any;
    call3(CALL_BIND, (word)server, (word)&any, sizeof any);
    call3(CALL_LISTEN, (word)server, 4, 0);
    call3(CALL_GETSOCKNAME, (word)server, (word)to, (word)&length);
    return server;
}

// 客と、受けた側を作る。
static void joined(sword server, struct address *to, sword *client, sword *accepted) {
    *client = socket_of(AF_INET, STREAM);
    call3(CALL_CONNECT, (word)*client, (word)to, sizeof *to);
    *accepted = call4(CALL_ACCEPT4, (word)server, 0, 0, 0);
}

static void internet(void) {
    watch();
    struct address to = { 0, 0, 0, 0 };
    sword server = listening(&to);
    armed(server, REAL);
    sword client, accepted;
    joined(server, &to, &client, &accepted);
    arrived("incoming", server);

    armed(accepted, REAL);
    send(client, 1);
    arrived("data", accepted);
    shut(client, SHUT_WR);
    arrived("peer stops writing", accepted);
    finish(client);
    arrived("peer closed after stopping", accepted);
    finish(accepted);

    joined(server, &to, &client, &accepted);
    armed(accepted, REAL);
    finish(client);
    arrived("peer closed", accepted);
    send(accepted, 1);
    arrived("write after close", accepted);

    joined(server, &to, &client, &accepted);
    armed(accepted, REAL);
    shut(accepted, SHUT_WR);
    arrived("own shutdown", accepted);
    finish(client);
    arrived("peer closed after own shutdown", accepted);

    joined(server, &to, &client, &accepted);
    armed(client, REAL);
    while (send(client, sizeof payload) > 0) { }
    arrived("full", client);
    control(accepted, F_SETFL, O_NONBLOCK);
    while (call5(CALL_RECVFROM, (word)accepted, (word)payload, sizeof payload, DONTWAIT, 0) > 0) { }
    arrived("drained", client);

    client = socket_of(AF_INET, STREAM);
    armed(client, REAL);
    number("connect", call3(CALL_CONNECT, (word)client, (word)&to, sizeof to));
    arrived("connected", client);
    call4(CALL_ACCEPT4, (word)server, 0, 0, 0);

    struct address gone = { 0, 0, 0, 0 };
    sword closing = listening(&gone);
    finish(closing);
    client = socket_of(AF_INET, STREAM);
    armed(client, REAL);
    control(client, F_SETFL, O_ASYNC);
    number("refused", call3(CALL_CONNECT, (word)client, (word)&gone, sizeof gone));
    arrived("refusal", client);

    sword datagram = socket_of(AF_INET, DGRAM);
    struct address any = { AF_INET, 0, 0x0100007f, 0 };
    word length = sizeof any;
    call3(CALL_BIND, (word)datagram, (word)&any, sizeof any);
    call3(CALL_GETSOCKNAME, (word)datagram, (word)&any, (word)&length);
    armed(datagram, REAL);
    sword sender = socket_of(AF_INET, DGRAM);
    call3(CALL_CONNECT, (word)sender, (word)&any, sizeof any);
    send(sender, 1);
    arrived("udp data", datagram);
    finish(datagram);
    armed(sender, REAL);
    send(sender, 1);
    arrived("udp refused", sender);

    // 読んで待つ間に届いたものは知らせない
    joined(server, &to, &client, &accepted);
    armed(accepted, REAL);
    control(accepted, F_SETFL, O_ASYNC);
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        pause_briefly();
        send(client, 1);
        leave(0);
    }
    number("read", call3(CALL_READ, (word)accepted, (word)payload, 1));
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
    arrived("while reading", accepted);
}

// `end` に待たずに書けるか。
static int writable(sword end) {
    struct { int fd; short events, revents; } asked = { (int)end, 4, 0 };
    call3(SYS_poll, (word)&asked, 1, 0);
    return (asked.revents & 4) != 0;
}

static char big[1 << 19];

// `UNIX` の流れが一杯になる所と、その後の知らせと、分けて書く書き込み。
static void full(void) {
    watch();
    int ends[2];
    static const word sizes[] = { 1, 193, 961, 2000, 3777, 8000, 16000, 36544, 300000 };
    for (word i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
        control(ends[0], F_SETFL, O_NONBLOCK);
        number("size", (sword)sizes[i]);
        sword taken, count = 0, unwritable = -1;
        for (;;) {
            if (unwritable < 0 && !writable(ends[0])) unwritable = count;
            taken = call3(CALL_WRITE, (word)ends[0], (word)big, sizes[i]);
            if (taken < 0) break;
            count++;
        }
        int queued = 0;
        call3(CALL_IOCTL, (word)ends[0], 0x5411, (word)&queued);
        number("writes", count);
        number("refused", taken);
        number("queued", queued);
        number("unwritable after", unwritable);
        finish(ends[0]);
        finish(ends[1]);
    }
    // 詰まった後に空くと、`POLL_OUT` が届く
    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    armed(ends[0], REAL);
    while (call3(CALL_WRITE, (word)ends[0], (word)big, 8000) > 0) {}
    arrived("filled", ends[0]);
    sword got = 0;
    while (got < 192000) got += call3(CALL_READ, (word)ends[1], (word)big, sizeof big);
    arrived("drained", ends[0]);
    finish(ends[0]);
    finish(ends[1]);
    // 待つ書き込みは、読む側が読むにつれて全てが入る
    call4(CALL_SOCKETPAIR, AF_UNIX, STREAM, 0, (word)ends);
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        finish(ends[0]);
        sword total = 0, count;
        while ((count = call3(CALL_READ, (word)ends[1], (word)big, sizeof big)) > 0) total += count;
        number("child read", total);
        leave(0);
    }
    finish(ends[1]);
    number("wrote", call3(CALL_WRITE, (word)ends[0], (word)big, sizeof big));
    number("wrote again", call3(CALL_WRITE, (word)ends[0], (word)big, sizeof big));
    finish(ends[0]);
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
}

int start(word *stack) {
    const char *scene = (const char *)stack[2];
    if (scene[0] == 'p') pipes();
    else if (scene[0] == 'f') full();
    else if (scene[0] == 'l') local();
    else if (scene[0] == 'i') internet();
    else if (scene[0] == 's') socket_owners();
    else owners();
    return 0;
}
