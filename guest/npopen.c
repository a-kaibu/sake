/*
 * 名前付きのパイプの作り方と開き方 (CreateNamedPipe・CreateFile・WaitNamedPipe)、端の問い合わせ、ファイルの関数の答え。
 */
#include "np.h"

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *position, DWORD method);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE handle, HANDLE to, HANDLE *made, DWORD access, BOOL inherit, DWORD options);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI CreateFileW(const unsigned short *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags,
                                 HANDLE template);

typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD serial;
    DWORD high;
    DWORD low;
    DWORD links;
    DWORD index[2];
} INFORMATION;

IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *info);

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

static HANDLE get(const char *label, const char *name, DWORD access, DWORD share, DWORD disposition, DWORD flags) {
    HANDLE pipe;
    SetLastError(MARK);
    pipe = CreateFileA(name, access, share, NULL, disposition, flags, NULL);
    say(label, pipe != INVALID_HANDLE_VALUE, GetLastError());
    end();
    return pipe;
}

/* 頼んだ権利で、書く・覗く・読み方を変えることができるか。 */
static void rights(const char *name, DWORD way, DWORD access) {
    HANDLE one = server(name, way, 0, 1, 64);
    HANDLE pipe;
    put_dec(way);
    put(" ");
    put_hex(access);
    put(" ");
    pipe = get("rights", name, access, 0, OPEN_EXISTING, 0);
    if (pipe != INVALID_HANDLE_VALUE) {
        state(" info", pipe);
        wr(" write", pipe, "a");
        pk(" peek", pipe, 8);
        mode(" mode", pipe, NOWAIT);
        rd(" read", pipe, 8);
        act(" flush", FLUSH, pipe);
        shut(pipe);
    }
    shut(one);
}

static void try_get(const char *label, const char *name, DWORD access, DWORD share, DWORD disposition, DWORD flags) {
    HANDLE one = server(name, DUPLEX, 0, 1, 64);
    HANDLE pipe = get(label, name, access, share, disposition, flags);
    if (pipe != INVALID_HANDLE_VALUE) {
        state(" info", pipe);
        shut(pipe);
    }
    shut(one);
}

static void waiting(const char *label, const char *name, DWORD milliseconds) {
    Job *job = fresh(WAIT, NULL);
    job->name = name;
    job->len = milliseconds;
    start(job, label);
    if (job->thread != NULL) {
        WaitForSingleObject(job->thread, INFINITE);
        later(job, " then");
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
    static const DWORD opens[] = {0, 1, 2, 3, 4, 8, 0x80000003u, 0x40000003u, 0x80003u, 0x10000003u, 0x20000003u, 0x40003u, 0x100003u, 0x1000003u, 0x10003u, 0x20003u, 0x80001u, 0xC0080003u, 0x103u};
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
    three = make("two.other room", P "sake.b", DUPLEX | ASYNC, MESSAGE, 3, 128, 256, 5);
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
    get("two.client left open", P "sake.b", READ_WRITE, 0, OPEN_EXISTING, 0);
    waiting("two.client left wait", P "sake.b", 10);
    state(" client", two);
    refused("two.client left first", DUPLEX | FIRST, 0, 2);
    refused("two.client left other way", 1, 0, 1);
    refused("two.client left", DUPLEX, 0, 1);
    refused("two.client left more", DUPLEX, 0, 5);
    shut(two);
    get("two.nothing left open", P "sake.b", READ_WRITE, 0, OPEN_EXISTING, 0);
}

static void opening(void) {
    static const DWORD accesses[] = {0, 1, 2, 3, 4, 8, 0x80, 0x100, 0x20000u, 0x100000u, GENERIC_READ, GENERIC_WRITE, READ_WRITE, 0x10000000u, 0x20000000u, 0x02000000u, 0x10000u, 0x40000u};
    HANDLE one;
    HANDLE two;
    HANDLE three;
    DWORD way;
    DWORD i;
    get("open.missing", P "sake.none", READ_WRITE, 0, OPEN_EXISTING, 0);
    get("open.missing always", P "sake.none", READ_WRITE, 0, 4, 0);
    get("open.missing new", P "sake.none", READ_WRITE, 0, CREATE_NEW, 0);
    for (i = 0; i < sizeof accesses / sizeof *accesses; i++) {
        rights(P "sake.c", DUPLEX, accesses[i]);
    }
    for (i = 1; i <= 2u; i++) {
        rights(P "sake.c", i, 0);
        rights(P "sake.c", i, 1);
        rights(P "sake.c", i, 2);
        rights(P "sake.c", i, 4);
        rights(P "sake.c", i, 0x02000000u);
        rights(P "sake.c", i, 0x10000000u);
        rights(P "sake.c", i, 0x20000000u);
    }
    for (way = 1; way <= 2u; way++) {
        for (i = 0; i < 3u; i++) {
            static const DWORD three_ways[] = {GENERIC_READ, GENERIC_WRITE, READ_WRITE};
            one = server(P "sake.c", way, 0, 1, 64);
            put_dec(way);
            put_dec(i);
            put(" ");
            two = get("open.way", P "sake.c", three_ways[i], 0, OPEN_EXISTING, 0);
            if (two != INVALID_HANDLE_VALUE) {
                state(" info", two);
                shut(two);
            }
            shut(one);
        }
    }
    for (i = 0; i <= 7u; i++) {
        put_dec(i);
        put(" ");
        try_get("open.disposition", P "sake.c", READ_WRITE, i, i, 0);
    }
    try_get("open.upper", P "SAKE.C", READ_WRITE, 0, OPEN_EXISTING, 0);
    try_get("open.sync", P "sake.c", READ_WRITE, 0, OPEN_EXISTING, ASYNC);
    try_get("open.quality", P "sake.c", READ_WRITE, 0, OPEN_EXISTING, 0x00110000u);
    try_get("open.folder", P "sake.c", READ_WRITE, 0, OPEN_EXISTING, 0x02000000u);
    /* 二つの空きは、作った順に渡る。 */
    one = server(P "sake.c", DUPLEX, 0, 2, 64);
    two = server(P "sake.c", DUPLEX, 0, 2, 64);
    three = client(P "sake.c", READ_WRITE, 0);
    wr("order.write", three, "abc");
    pk("order.first", one, 8);
    pk("order.second", two, 8);
    get("order.second client", P "sake.c", GENERIC_READ, 0, OPEN_EXISTING, 0);
    get("order.third client", P "sake.c", READ_WRITE, 0, OPEN_EXISTING, 0);
    get("order.third client disposition", P "sake.c", READ_WRITE, 0, CREATE_NEW, 0);
    waiting("order.wait busy", P "sake.c", 1);
    waiting("order.wait default", P "sake.c", 0);
    shut(three);
    get("order.after client closed", P "sake.c", READ_WRITE, 0, OPEN_EXISTING, 0);
    shut(one);
    shut(two);
}

static Job *begin_wait(const char *label, const char *name, DWORD milliseconds) {
    Job *job = fresh(WAIT, NULL);
    job->name = name;
    job->len = milliseconds;
    start(job, label);
    return job;
}

static void waits(void) {
    HANDLE one;
    HANDLE two;
    HANDLE three;
    Job *job;
    Job *other;
    waiting("wait.missing", P "sake.none", 10);
    waiting("wait.missing nowait", P "sake.none", 1);
    waiting("wait.file", "sake.pipe", 10);
    waiting("wait.no tail", "\\\\.\\pipe", 10);
    waiting("wait.empty tail", P, 10);
    waiting("wait.slashes", "//./pipe/sake.none", 10);
    one = make("wait.server", P "sake.d", DUPLEX, 0, 2, 0, 0, 30);
    waiting("wait.listening", P "sake.d", 10);
    waiting("wait.listening again", P "sake.d", 0);
    waiting("wait.listening upper", P "SAKE.D", 0xFFFFFFFFu);
    waiting("wait.listening slashes", "//./pipe/sake.d", 10);
    waiting("wait.listening host", "\\\\localhost\\pipe\\sake.d", 10);
    two = client(P "sake.d", READ_WRITE, 0);
    waiting("wait.busy", P "sake.d", 20);
    waiting("wait.busy default", P "sake.d", 0);
    job = begin_wait("wait.forever", P "sake.d", 0xFFFFFFFFu);
    three = server(P "sake.d", DUPLEX, 0, 2, 0);
    later(job, "wait.forever new instance");
    shut(client(P "sake.d", READ_WRITE, 0));
    job = begin_wait("wait.forever", P "sake.d", 0xFFFFFFFFu);
    other = begin_wait("wait.forever other", P "sake.d", 0xFFFFFFFFu);
    shut(three);
    later(job, "wait.forever instance closed");
    shut(two);
    later(job, "wait.forever client closed");
    act("wait.disconnect", DISCONNECT, one);
    later(job, "wait.forever disconnected");
    waiting("wait.disconnected", P "sake.d", 10);
    get("open.disconnected", P "sake.d", READ_WRITE, 0, OPEN_EXISTING, 0);
    other = other->thread != NULL ? other : NULL;
    job = fresh(CONNECT, one);
    start(job, "wait.connect");
    if (other != NULL) {
        later(other, "wait.forever other listening");
    }
    two = client(P "sake.d", READ_WRITE, 0);
    later(job, "wait.connected");
    job = begin_wait("wait.gone", P "sake.d", 0xFFFFFFFFu);
    shut(one);
    later(job, "wait.gone server closed");
    shut(two);
    if (job->thread != NULL) {
        later(job, "wait.gone client closed");
    }
}

static void files(const char *label, HANDLE pipe) {
    DWORD high = 0x5555u;
    LONGLONG size = 0x5555;
    BOOL ok;
    DWORD value;
    put(label);
    put("\r\n");
    SetLastError(MARK);
    value = GetFileType(pipe);
    say(" type", (BOOL)value, GetLastError());
    end();
    SetLastError(MARK);
    value = GetFileSize(pipe, &high);
    say(" size", (BOOL)value, GetLastError());
    field("high", high);
    end();
    SetLastError(MARK);
    ok = GetFileSizeEx(pipe, &size);
    say(" size ex", ok, GetLastError());
    field("size", (DWORD)size);
    end();
    SetLastError(MARK);
    value = SetFilePointer(pipe, 5, NULL, 0);
    say(" pointer", (BOOL)value, GetLastError());
    end();
    SetLastError(MARK);
    ok = SetFilePointerEx(pipe, 1, &size, 1);
    say(" pointer ex", ok, GetLastError());
    field("position", (DWORD)size);
    end();
    SetLastError(MARK);
    ok = SetEndOfFile(pipe);
    say(" end", ok, GetLastError());
    end();
    SetLastError(MARK);
    value = WaitForSingleObject(pipe, 0);
    say(" wait", (BOOL)value, GetLastError());
    end();
}

static void others(void) {
    HANDLE one = server(P "sake.e", DUPLEX, 0, 1, 64);
    HANDLE two;
    HANDLE copy = NULL;
    HANDLE event = CreateEventA(NULL, TRUE, FALSE, NULL);
    HANDLE file = CreateFileA("sake_np.tmp", READ_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE wrong[4];
    DWORD i;
    INFORMATION info;
    static const unsigned short wide[] = {'\\', '\\', '.', '\\', 'p', 'i', 'p', 'e', '\\', 0x3042, 'x', 0};
    files("files.listening", one);
    SetLastError(MARK);
    i = GetFileAttributesA(P "sake.e");
    say("files.attributes free", (BOOL)i, GetLastError());
    end();
    act("files.attributes then connect", CONNECT, one);
    act("files.attributes then disconnect", DISCONNECT, one);
    shut(one);
    one = server(P "sake.e", DUPLEX, 0, 1, 64);
    two = client(P "sake.e", READ_WRITE, 0);
    files("files.server", one);
    files("files.client", two);
    wr("files.write", two, "abc");
    for (i = 0; i < 2u; i++) {
        BOOL ok;
        info.attributes = info.high = info.low = info.links = 0x5555u;
        SetLastError(MARK);
        ok = GetFileInformationByHandle(i == 0 ? one : two, &info);
        say("files.information", ok, GetLastError());
        field("attributes", info.attributes);
        field("high", info.high);
        field("low", info.low);
        field("links", info.links);
        end();
    }
    files("files.server with bytes", one);
    files("files.client with bytes", two);
    SetLastError(MARK);
    i = GetFileAttributesA(P "sake.e");
    say("files.attributes", (BOOL)i, GetLastError());
    end();
    SetLastError(MARK);
    i = GetFileAttributesA(P "sake.none");
    say("files.attributes missing", (BOOL)i, GetLastError());
    end();
    /* 複製した端は、両方を閉じて初めて閉じる。 */
    DuplicateHandle(GetCurrentProcess(), two, GetCurrentProcess(), &copy, 0, FALSE, 2);
    shut(two);
    rd("copy.read", one, 8);
    wr("copy.write", copy, "def");
    shut(copy);
    rd("copy.read closed", one, 8);
    rd("copy.read end", one, 8);
    shut(one);
    wrong[0] = NULL;
    wrong[1] = event;
    wrong[2] = file;
    wrong[3] = INVALID_HANDLE_VALUE;
    for (i = 0; i < 4u; i++) {
        put_dec(i);
        put(" ");
        act("wrong.connect", CONNECT, wrong[i]);
        act("wrong.disconnect", DISCONNECT, wrong[i]);
        state("wrong.info", wrong[i]);
        mode("wrong.mode", wrong[i], 0);
        two = wrong[i];
        trade("wrong.transact", two, "abc", 3);
    }
    CloseHandle(event);
    CloseHandle(file);
    DeleteFileA("sake_np.tmp");
    SetLastError(MARK);
    one = CreateNamedPipeW(wide, DUPLEX, 0, 1, 0, 0, 0, NULL);
    say("wide.make", one != INVALID_HANDLE_VALUE, GetLastError());
    end();
    SetLastError(MARK);
    i = (DWORD)WaitNamedPipeW(wide, 10);
    say("wide.wait", (BOOL)i, GetLastError());
    end();
    SetLastError(MARK);
    two = CreateFileW(wide, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    say("wide.open", two != INVALID_HANDLE_VALUE, GetLastError());
    end();
    shut(two);
    shut(one);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names();
    spellings();
    arguments();
    instances();
    opening();
    waits();
    others();
    ExitProcess(42);
}
