/*
 * 名前付きのパイプの開き方 (CreateFile・WaitNamedPipe) と、ファイルの関数の答え。
 */
#define NP_WAITS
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

static HANDLE make(const char *label, const char *name, DWORD open, DWORD how, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout) {
    HANDLE pipe;
    SetLastError(MARK);
    pipe = CreateNamedPipeA(name, open, how, instances, out_size, in_size, timeout, NULL);
    say(label, pipe != INVALID_HANDLE_VALUE, GetLastError());
    end();
    return pipe;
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
    Job *reading;
    Job *flushing;
    put_dec(way);
    put(" ");
    put_hex(access);
    put(" ");
    pipe = get("rights", name, access, 0, OPEN_EXISTING, 0);
    if (pipe == INVALID_HANDLE_VALUE) {
        shut(one);
        return;
    }
    state(" info", pipe);
    wr(" write", pipe, "a");
    pk(" peek", pipe, 8);
    mode(" mode", pipe, NOWAIT);
    mode(" mode", pipe, 0);
    reading = rd(" read", pipe, 8);
    if (reading->thread != NULL) {
        wr(" server write", one, "b");
        later(reading, " read done");
    }
    flushing = act(" flush", FLUSH, pipe);
    shut(one);
    if (flushing->thread != NULL) {
        later(flushing, " flush done");
    }
    shut(pipe);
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
    /* 相手の端だけが残っている名前。 */
    one = server(P "sake.d", DUPLEX, 0, 1, 64);
    two = client(P "sake.d", READ_WRITE, 0);
    shut(one);
    waiting("wait.client left", P "sake.d", 10);
    shut(two);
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
}

/* 端 pipe の情報と、終わりから動かした位置。 */
static void tail(const char *label, HANDLE pipe) {
    INFORMATION info;
    BOOL ok;
    DWORD value;
    info.attributes = 0x5555u;
    SetLastError(MARK);
    ok = GetFileInformationByHandle(pipe, &info);
    say(label, ok, GetLastError());
    field("attributes", info.attributes);
    end();
    SetLastError(MARK);
    value = SetFilePointer(pipe, 7, NULL, 2);
    say(" from end", (BOOL)value, GetLastError());
    end();
    SetLastError(MARK);
    value = SetFilePointer(pipe, 0, NULL, 1);
    say(" then", (BOOL)value, GetLastError());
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

static void later_waits(void) {
    HANDLE one;
    HANDLE two;
    Job *job;
    Job *other;
    DWORD i;
    /* 空きを待つ二つのスレッドと、一つの空き。 */
    one = make("both.server", P "sake.f", DUPLEX, 0, 1, 0, 0, 0);
    two = client(P "sake.f", READ_WRITE, 0);
    waiting("both.default", P "sake.f", 0);
    job = begin_wait("both.first", P "sake.f", 0xFFFFFFFFu);
    other = begin_wait("both.second", P "sake.f", 0xFFFFFFFFu);
    shut(two);
    act("both.disconnect", DISCONNECT, one);
    two = NULL;
    {
        Job *connect = act("both.connect", CONNECT, one);
        for (i = 0; i < 2u; i++) {
            Job *each = i == 0 ? job : other;
            put_dec(i);
            put(" ");
            if (each->thread != NULL) {
                later(each, "both.woken");
            }
        }
        two = client(P "sake.f", READ_WRITE, 0);
        if (job->thread != NULL) {
            later(job, "both.first later");
        }
        if (other->thread != NULL) {
            later(other, "both.second later");
        }
        later(connect, "both.connected");
    }
    job = begin_wait("both.first", P "sake.f", 0xFFFFFFFFu);
    other = begin_wait("both.second", P "sake.f", 0xFFFFFFFFu);
    shut(one);
    later(job, "both.first gone");
    later(other, "both.second gone");
    shut(two);
    /* いつまでも待つと決めた名前。 */
    one = make("endless.server", P "sake.h", DUPLEX, 0, 1, 0, 0, 0xFFFFFFFFu);
    two = client(P "sake.h", READ_WRITE, 0);
    job = begin_wait("endless.default", P "sake.h", 0);
    waiting("endless.short", P "sake.h", 10);
    shut(one);
    later(job, "endless.gone");
    shut(two);
}

static void later_names(void) {
    static const unsigned short wide[] = {'\\', '\\', '.', '\\', 'p', 'i', 'p', 'e', '\\', 'S', 'a', 'k', 'e', '.', 'g', 0};
    static unsigned short long_name[320];
    static char long_text[320];
    HANDLE one;
    HANDLE two;
    DWORD i;
    DWORD n;
    DWORD state_value = 0x5555u;
    DWORD instances = 0x5555u;
    BOOL ok;
    one = server(P "sake.g", DUPLEX, MESSAGE | READ_MESSAGE, 2, 64);
    waiting("names.question", "\\\\?\\pipe\\sake.g", 10);
    waiting("names.dots", P "x\\..\\sake.g", 10);
    waiting("names.end", P "sake.g. ", 10);
    waiting("names.other device", "\\\\.\\sake.none", 10);
    waiting("names.other host", "\\\\localhost\\sake.none", 10);
    waiting("names.drive", "C:\\sake.none", 10);
    waiting("names.nothing", "", 10);
    waiting("names.localhost pipe", "\\\\localhost\\pipe", 10);
    waiting("names.localhost empty tail", "\\\\localhost\\pipe\\", 10);
    SetLastError(MARK);
    two = CreateNamedPipeW(wide, DUPLEX, MESSAGE, 2, 32, 32, 0, NULL);
    say("wide.second", two != INVALID_HANDLE_VALUE, GetLastError());
    end();
    state("wide.state", two);
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateW(two, &state_value, &instances, NULL, NULL, NULL, 0);
    say("wide.handle state", ok, GetLastError());
    field("mode", state_value);
    field("instances", instances);
    end();
    SetLastError(MARK);
    ok = GetNamedPipeHandleStateW(NULL, &state_value, NULL, NULL, NULL, NULL, 0);
    say("wide.handle state null", ok, GetLastError());
    end();
    shut(two);
    SetLastError(MARK);
    two = CreateFileW(wide, READ_WRITE, 0, NULL, 4, 0, NULL);
    say("wide.open always", two != INVALID_HANDLE_VALUE, GetLastError());
    end();
    act("cut.disconnect", DISCONNECT, one);
    files("cut.server", one);
    tail("cut.server information", one);
    files("cut.client", two);
    tail("cut.client information", two);
    shut(two);
    shut(one);
    /* 名前の長さ。 */
    for (i = 0; i < 9u; i++) {
        long_name[i] = wide[i];
        long_text[i] = (char)wide[i];
    }
    for (n = 256; n <= 300u; n += n < 266u ? 1u : 17u) {
        for (i = 9; i < n; i++) {
            long_name[i] = 'n';
            long_text[i] = 'n';
        }
        long_name[n] = 0;
        long_text[n] = 0;
        put_dec(n);
        put(" ");
        SetLastError(MARK);
        one = CreateNamedPipeW(long_name, DUPLEX, 0, 1, 0, 0, 0, NULL);
        say("long.make wide", one != INVALID_HANDLE_VALUE, GetLastError());
        end();
        waiting("long.wait", long_text, 10);
        SetLastError(MARK);
        ok = WaitNamedPipeW(long_name, 10);
        say("long.wait wide", ok, GetLastError());
        end();
        SetLastError(MARK);
        two = CreateFileW(long_name, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
        say("long.open wide", two != INVALID_HANDLE_VALUE, GetLastError());
        end();
        shut(two);
        shut(one);
    }
}

/* 待つ名前の綴りと、書いたまま読む長い名前。 */
static void last_names(void) {
    static const unsigned short head[] = {'\\', '\\', '?', '\\', 'p', 'i', 'p', 'e', '\\', 0};
    static unsigned short long_name[320];
    static char long_text[320];
    HANDLE one;
    HANDLE two;
    DWORD attributes;
    DWORD i;
    DWORD n;
    one = server(P "sake.i\\x", DUPLEX, 0, 1, 64);
    waiting("last.itself", P "sake.i\\x", 10);
    waiting("last.slash", P "sake.i/x", 10);
    waiting("last.pipe upper", "\\\\.\\PIPE\\sake.i\\x", 10);
    waiting("last.host upper", "\\\\LOCALHOST\\pipe\\sake.i\\x", 10);
    waiting("last.host slashes", "//localhost/pipe/sake.i/x", 10);
    waiting("last.double before", "\\\\.\\\\pipe\\sake.i\\x", 10);
    waiting("last.double after", P "\\sake.i\\x", 10);
    waiting("last.double inside", P "sake.i\\\\x", 10);
    waiting("last.dot before", "\\\\.\\.\\pipe\\sake.i\\x", 10);
    waiting("last.back before", "\\\\.\\x\\..\\pipe\\sake.i\\x", 10);
    waiting("last.end", P "sake.i\\x\\", 10);
    waiting("last.triple after", P "\\\\sake.i\\x", 10);
    waiting("last.only double", P "\\", 10);
    shut(one);
    for (i = 0; i < 9u; i++) {
        long_name[i] = head[i];
        long_text[i] = (char)head[i];
    }
    for (n = 259; n <= 283u; n += n < 262u ? 1u : 21u) {
        for (i = 9; i < n; i++) {
            long_name[i] = 'n';
            long_text[i] = 'n';
        }
        long_name[n] = 0;
        long_text[n] = 0;
        put_dec(n);
        put(" ");
        one = make("exact.make", long_text, DUPLEX, 0, 1, 0, 0, 0);
        two = get("exact.open", long_text, READ_WRITE, 0, OPEN_EXISTING, 0);
        shut(two);
        shut(one);
        SetLastError(MARK);
        one = CreateNamedPipeW(long_name, DUPLEX, 0, 1, 0, 0, 0, NULL);
        say("exact.make wide", one != INVALID_HANDLE_VALUE, GetLastError());
        end();
        SetLastError(MARK);
        two = CreateFileW(long_name, READ_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
        say("exact.open wide", two != INVALID_HANDLE_VALUE, GetLastError());
        end();
        shut(two);
        shut(one);
        long_text[2] = '.';
        two = get("long.open", long_text, READ_WRITE, 0, OPEN_EXISTING, 0);
        shut(two);
        SetLastError(MARK);
        attributes = GetFileAttributesA(long_text);
        say("long.attributes", attributes, GetLastError());
        end();
        long_text[2] = '?';
        one = make("exact.again", long_text, DUPLEX, 0, 1, 0, 0, 0);
        SetLastError(MARK);
        attributes = GetFileAttributesA(long_text);
        say("exact.attributes", attributes, GetLastError());
        end();
        shut(one);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    opening();
    waits();
    others();
    later_waits();
    later_names();
    last_names();
    ExitProcess(42);
}
