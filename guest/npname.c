/*
 * 名前付きのパイプの作り方 (CreateNamedPipe): 名前の綴り、引数、同じ名前の二つ目以降。
 */
#include "np.h"

#define P "\\\\.\\pipe\\"

static char long_name[400];

static HANDLE make(const char *label, const char *name, DWORD open, DWORD how, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout) {
    HANDLE pipe;
    SetLastError(MARK);
    pipe = CreateNamedPipeA(name, open, how, instances, out_size, in_size, timeout, NULL);
    say(label, pipe != INVALID_HANDLE_VALUE, GetLastError());
    end();
    return pipe;
}

static void try_make(const char *label, const char *name, DWORD open, DWORD how, DWORD instances) {
    HANDLE pipe = make(label, name, open, how, instances, 0, 0, 0);
    if (pipe != INVALID_HANDLE_VALUE) {
        state(" info", pipe);
        shut(pipe);
    }
}

static void names(void) {
    DWORD i;
    try_make("name.plain", P "sake", DUPLEX, 0, 1);
    try_make("name.upper", "\\\\.\\PIPE\\sake", DUPLEX, 0, 1);
    try_make("name.slashes", "//./pipe/sake", DUPLEX, 0, 1);
    try_make("name.folder", P "sake\\two", DUPLEX, 0, 1);
    try_make("name.slash inside", P "sake/two", DUPLEX, 0, 1);
    try_make("name.question", "\\\\?\\pipe\\sake", DUPLEX, 0, 1);
    try_make("name.host", "\\\\localhost\\pipe\\sake", DUPLEX, 0, 1);
    try_make("name.empty tail", P, DUPLEX, 0, 1);
    try_make("name.no tail", "\\\\.\\pipe", DUPLEX, 0, 1);
    try_make("name.file", "sake.pipe", DUPLEX, 0, 1);
    try_make("name.other device", "\\\\.\\sake\\two", DUPLEX, 0, 1);
    try_make("name.empty", "", DUPLEX, 0, 1);
    try_make("name.null", NULL, DUPLEX, 0, 1);
    try_make("name.odd", P "a b*?<>|\".", DUPLEX, 0, 1);
    try_make("name.trailing", P "sake. ", DUPLEX, 0, 1);
    try_make("name.dots", P "a\\..\\sake", DUPLEX, 0, 1);
    for (i = 0; i < 380u; i++) {
        long_name[i] = i < 9u ? (P)[i] : 'x';
    }
    long_name[256] = 0;
    try_make("name.256", long_name, DUPLEX, 0, 1);
    long_name[256] = 'x';
    long_name[257] = 0;
    try_make("name.257", long_name, DUPLEX, 0, 1);
    long_name[257] = 'x';
    long_name[270] = 0;
    try_make("name.270", long_name, DUPLEX, 0, 1);
}

/* 作った名前と違う綴りで開く。 */
static void spelled(const char *label, const char *made, const char *opened) {
    HANDLE one = server(made, DUPLEX, 0, 1, 64);
    HANDLE two = client(opened, READ_WRITE, 0);
    say(label, two != INVALID_HANDLE_VALUE, 0);
    end();
    if (two != INVALID_HANDLE_VALUE) {
        shut(two);
    }
    if (one != INVALID_HANDLE_VALUE) {
        shut(one);
    }
}

static void spellings(void) {
    DWORD i;
    spelled("spelled.slash", P "sake/two", P "sake\\two");
    spelled("spelled.slash question", "\\\\?\\pipe\\sake/two", P "sake\\two");
    spelled("spelled.slash question itself", "\\\\?\\pipe\\sake/two", "\\\\?\\pipe\\sake/two");
    spelled("spelled.trailing", P "sake. ", P "sake");
    spelled("spelled.trailing itself", P "sake. ", P "sake. ");
    spelled("spelled.trailing question", "\\\\?\\pipe\\sake. ", P "sake. ");
    spelled("spelled.dots", P "a\\..\\sake", P "sake");
    spelled("spelled.dots question", "\\\\?\\pipe\\a\\..\\sake", P "sake");
    spelled("spelled.dot", P "a\\.\\sake", P "a\\sake");
    spelled("spelled.double", P "a\\\\sake", P "a\\sake");
    spelled("spelled.end", P "sake\\", P "sake");
    spelled("spelled.end itself", P "sake\\", P "sake\\");
    spelled("spelled.wide case", P "SaKe\\TwO", "\\\\.\\Pipe\\sAkE\\tWo");
    spelled("spelled.host", P "sake", "\\\\localhost\\pipe\\sake");
    try_make("name.device", "\\\\.\\sake", DUPLEX, 0, 1);
    try_make("name.pipes", "\\\\.\\pipes\\sake", DUPLEX, 0, 1);
    for (i = 0; i < 380u; i++) {
        long_name[i] = i < 9u ? (P)[i] : 'x';
    }
    for (i = 258; i < 270u; i++) {
        long_name[i] = 0;
        put_dec(i);
        put(" ");
        try_make("name.long", long_name, DUPLEX, 0, 1);
        long_name[i] = 'x';
    }
}

static void arguments(void) {
    static const DWORD opens[] = {0, 1, 2, 3, 4, 8, 0x80000003u, 0x80003u, 0x10000003u, 0x20000003u, 0x40003u, 0x100003u, 0x1000003u, 0x10003u, 0x20003u, 0x80001u, 0x103u};
    static const DWORD modes[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 0xEu, 0x10u, 0x20u, 0x100u};
    static const DWORD counts[] = {0, 1, 2, 254, 255, 256, 0xFFFFFFFFu};
    static const DWORD rooms[] = {0, 1, 100, 4096, 4097, 65536, 0x100000u};
    static const DWORD times[] = {0, 1, 50, 0xFFFFFFFFu};
    DWORD i;
    for (i = 0; i < sizeof opens / sizeof *opens; i++) {
        put_hex(opens[i]);
        put(" ");
        try_make("open", P "sake.a", opens[i], 0, 1);
    }
    for (i = 0; i < sizeof modes / sizeof *modes; i++) {
        put_hex(modes[i]);
        put(" ");
        try_make("mode", P "sake.a", DUPLEX, modes[i], 1);
    }
    for (i = 0; i < sizeof counts / sizeof *counts; i++) {
        put_hex(counts[i]);
        put(" ");
        try_make("count", P "sake.a", DUPLEX, 0, counts[i]);
    }
    for (i = 0; i < sizeof rooms / sizeof *rooms; i++) {
        HANDLE pipe = make("room", P "sake.a", DUPLEX, 0, 1, rooms[i], i == 2 ? 7 : rooms[i], 0);
        state(" info", pipe);
        shut(pipe);
    }
    for (i = 0; i < sizeof times / sizeof *times; i++) {
        HANDLE pipe = make("timeout", P "sake.a", DUPLEX, 0, 1, 0, 0, times[i]);
        shut(pipe);
    }
    /* 拒む順。 */
    make("order.count and name", "sake.pipe", DUPLEX, 0, 0, 0, 0, 0);
    make("order.open and name", "sake.pipe", 8, 0, 1, 0, 0, 0);
    make("order.mode and name", "sake.pipe", DUPLEX, 0x100, 1, 0, 0, 0);
}

/* 同じ名前の二つ目以降。 */
static void refused(const char *label, DWORD open, DWORD how, DWORD count) {
    HANDLE pipe = make(label, P "sake.b", open, how, count, 64, 64, 77);
    if (pipe != INVALID_HANDLE_VALUE) {
        state(" made", pipe);
        shut(pipe);
    }
}

static void instances(void) {
    HANDLE one = make("two.first", P "sake.b", DUPLEX, MESSAGE, 3, 64, 64, 77);
    HANDLE two;
    HANDLE three;
    refused("two.first flag", DUPLEX | FIRST, MESSAGE, 3);
    refused("two.other way", 1, MESSAGE, 3);
    refused("two.other type", DUPLEX, 0, 3);
    refused("two.other count and way", 1, 0, 2);
    refused("two.count of one", DUPLEX, MESSAGE, 1);
    two = make("two.other count", P "SAKE.B", DUPLEX, MESSAGE | READ_MESSAGE | NOWAIT | 8u, 2, 64, 64, 77);
    state(" first", one);
    state(" second", two);
    three = make("two.other room", P "sake.b", DUPLEX, MESSAGE, 3, 128, 256, 5);
    state(" third", three);
    refused("two.fourth", DUPLEX, MESSAGE, 255);
    refused("two.fourth other type", DUPLEX, 0, 255);
    refused("two.fourth other way", 1, MESSAGE, 255);
    refused("two.fourth first", DUPLEX | FIRST, MESSAGE, 255);
    shut(two);
    two = make("two.again", P "sake.b", DUPLEX, MESSAGE, 3, 64, 64, 77);
    shut(one);
    shut(two);
    shut(three);
    one = make("two.all closed", P "sake.b", 1, 0, 1, 64, 64, 77);
    state(" info", one);
    shut(one);
    one = make("two.first alone", P "sake.b", DUPLEX | FIRST, 0, 2, 64, 64, 0);
    two = make("two.behind first", P "sake.b", DUPLEX, 0, 2, 64, 64, 0);
    shut(one);
    refused("two.first behind", DUPLEX | FIRST, 0, 2);
    shut(two);
    /* 相手の端だけが残っていれば、名前も残る。 */
    one = server(P "sake.b", DUPLEX, 0, 1, 64);
    two = client(P "sake.b", READ_WRITE, 0);
    shut(one);
    client(P "sake.b", READ_WRITE, 0);
    state(" client", two);
    refused("two.client left first", DUPLEX | FIRST, 0, 2);
    refused("two.client left other way", 1, 0, 1);
    refused("two.client left", DUPLEX, 0, 1);
    refused("two.client left more", DUPLEX, 0, 5);
    shut(two);
    client(P "sake.b", READ_WRITE, 0);
    /* 同じ名前の中の順。 */
    one = server(P "sake.b", DUPLEX, 0, 2, 64);
    two = server(P "sake.b", DUPLEX, 0, 2, 64);
    three = client(P "sake.b", READ_WRITE, 0);
    act("order.first", CONNECT, one);
    wr("order.write", three, "abc");
    pk("order.peek", one, 8);
    pk("order.peek second", two, 8);
    shut(three);
    shut(one);
    shut(two);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names();
    spellings();
    arguments();
    instances();
    ExitProcess(42);
}
