/*
 * 名前付きのパイプの残りの規則: 置ける量 0、同期の端の取り消し、非同期に頼んだスレッドの終わり、切られて残った端、
 * 名前の無いパイプへの名前付きのパイプの関数、待たない書き込みと待つ読み、断る順。
 */
#include "np.h"

IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, LPVOID attributes, DWORD size);
IMPORT BOOL WINAPI CancelIo(HANDLE file);
IMPORT BOOL WINAPI CancelIoEx(HANDLE file, OVERLAPPED *overlapped);
IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);

#define N "\\\\.\\pipe\\sake.more"

static void answered(const char *label, BOOL ok) {
    say(label, ok, GetLastError());
    end();
}

static void no_room(DWORD way) {
    HANDLE one = server(N, DUPLEX, way, 1, 0);
    HANDLE two = client(N, READ_WRITE, 0);
    Job *job;
    put(way == 0 ? "== no room bytes\r\n" : "== no room messages\r\n");
    job = wr("zero.write", two, "abcdef");
    wr("zero.write nothing", one, "");
    pk("zero.peek", one, 8);
    if (job->thread != NULL) {
        rd("zero.read some", one, 2);
        later(job, "zero.write still");
        if (job->thread != NULL) {
            rd("zero.read rest", one, 8);
            later(job, "zero.write done");
        } else {
            rd("zero.read rest", one, 8);
        }
    }
    job = rd("zero.read waits", one, 8);
    wr("zero.write for it", two, "gh");
    later(job, "zero.read done");
    mode("zero.nowait", two, NOWAIT);
    wr("zero.write nowait", two, "ij");
    pk("zero.peek nowait", one, 8);
    job = rd("zero.read waits", one, 1);
    wr("zero.write nowait for it", two, "klm");
    if (job->thread != NULL) {
        later(job, "zero.read done");
    }
    pk("zero.peek after", one, 8);
    shut(two);
    shut(one);
}

static void full_nothing(void) {
    HANDLE one = server(N, DUPLEX, MESSAGE | READ_MESSAGE, 2, 4);
    HANDLE two = client(N, READ_WRITE, ASYNC);
    Job *job;
    put("== nothing on a full pipe\r\n");
    job = wr("full.write", two, "abcdef");
    wr("full.nothing", two, "");
    pk("full.peek", one, 8);
    rd("full.read", one, 8);
    if (job->thread != NULL) {
        later(job, "full.write done");
    }
    pk("full.peek rest", one, 8);
    rd("full.read nothing", one, 8);
    shut(two);
    shut(one);
}

static void cancels(void) {
    HANDLE one = server(N, DUPLEX, 0, 1, 4);
    HANDLE two;
    Job *job = act("cancel.connect", CONNECT, one);
    SetLastError(MARK);
    answered("cancel.io", CancelIo(one));
    SetLastError(MARK);
    answered("cancel.io ex", CancelIoEx(one, NULL));
    if (job->thread != NULL) {
        later(job, "cancel.connect done");
    }
    two = client(N, READ_WRITE, 0);
    job = rd("cancel.read", one, 4);
    SetLastError(MARK);
    answered("cancel.io ex", CancelIoEx(one, NULL));
    if (job->thread != NULL) {
        later(job, "cancel.read done");
    }
    job = wr("cancel.write", two, "abcdef");
    rd("cancel.read some", one, 1);
    SetLastError(MARK);
    answered("cancel.io ex", CancelIoEx(two, NULL));
    if (job->thread != NULL) {
        later(job, "cancel.write done");
    }
    pk("cancel.left", one, 8);
    wr("cancel.write", two, "xyz");
    job = act("cancel.flush", FLUSH, two);
    SetLastError(MARK);
    answered("cancel.io ex", CancelIoEx(two, NULL));
    if (job->thread != NULL) {
        later(job, "cancel.flush done");
    }
    rd("cancel.rest", one, 8);
    if (job->thread != NULL) {
        later(job, "cancel.flush done");
    }
    SetLastError(MARK);
    answered("cancel.nothing", CancelIoEx(one, NULL));
    shut(two);
    shut(one);
}

static OVERLAPPED over;
static HANDLE asked;
static char kept[16];

static DWORD WINAPI asker(LPVOID unused) {
    (void)unused;
    ReadFile(asked, kept, 4, NULL, &over);
    return 0;
}

/* 非同期の読みを頼んだスレッドが、済む前に終わる。 */
static void leavers(BOOL bound) {
    HANDLE one = server(N, DUPLEX | ASYNC, 0, 1, 16);
    HANDLE two = client(N, READ_WRITE, 0);
    HANDLE thread;
    HANDLE port = NULL;
    put(bound ? "== leaver bound\r\n" : "== leaver\r\n");
    if (bound) {
        port = CreateIoCompletionPort(one, NULL, 1, 1);
    }
    over.internal = over.internal_high = 0;
    asked = one;
    thread = CreateThread(NULL, 0, asker, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    Sleep(100);
    line("leaver.internal", over.internal);
    SetLastError(MARK);
    answered("leaver.cancel", CancelIo(one));
    line("leaver.internal", over.internal);
    wr("leaver.write", two, "abc");
    pk("leaver.peek", one, 8);
    line("leaver.internal", over.internal);
    shut(one);
    shut(two);
    if (port != NULL) {
        CloseHandle(port);
    }
}

/* 切られた端だけが残る名前。 */
static void leftover(void) {
    HANDLE one = server(N, DUPLEX, 0, 1, 16);
    HANDLE two = client(N, READ_WRITE, 0);
    HANDLE three;
    put("== leftover\r\n");
    SetFilePointer(two, 3, NULL, 0);
    act("left.disconnect", DISCONNECT, one);
    SetLastError(MARK);
    answered("left.size", (BOOL)GetFileSize(two, NULL));
    SetLastError(MARK);
    answered("left.type", (BOOL)GetFileType(two));
    SetLastError(MARK);
    answered("left.pointer", (BOOL)SetFilePointer(two, 1, NULL, 1));
    trade("left.trade", two, "abc", 8);
    trade("left.trade server", one, "abc", 8);
    shut(one);
    three = client(N, READ_WRITE, 0);
    state("left.state", two);
    one = server(N, 1, MESSAGE, 2, 16);
    if (one != INVALID_HANDLE_VALUE) {
        state("left.new", one);
        shut(one);
    }
    shut(two);
    client(N, READ_WRITE, 0);
    (void)three;
}

/* 名前の無いパイプに、名前付きのパイプの関数を使う。 */
static void nameless(void) {
    HANDLE read;
    HANDLE write;
    put("== nameless\r\n");
    CreatePipe(&read, &write, NULL, 16);
    state("nameless.read", read);
    state("nameless.write", write);
    act("nameless.connect", CONNECT, read);
    act("nameless.connect writer", CONNECT, write);
    trade("nameless.trade", write, "abc", 4);
    trade("nameless.trade reader", read, "abc", 4);
    mode("nameless.nowait reader", read, NOWAIT);
    rd("nameless.read empty", read, 4);
    mode("nameless.nowait writer", write, NOWAIT);
    wr("nameless.write", write, "0123456789");
    wr("nameless.write over", write, "0123456789");
    rd("nameless.read", read, 20);
    rd("nameless.read empty", read, 4);
    mode("nameless.message", read, READ_MESSAGE);
    state("nameless.read", read);
    act("nameless.disconnect writer", DISCONNECT, write);
    act("nameless.disconnect", DISCONNECT, read);
    wr("nameless.cut write", write, "abc");
    rd("nameless.cut read", read, 4);
    act("nameless.connect cut", CONNECT, read);
    shut(read);
    shut(write);
    CreatePipe(&read, &write, NULL, 0);
    state("nameless.default", read);
    shut(read);
    shut(write);
}

static void sizes(void) {
    HANDLE one = CreateNamedPipeA(N, DUPLEX, 0, 1, 10, 20, 0, NULL);
    HANDLE two = client(N, READ_WRITE, 0);
    HANDLE three;
    put("== sizes\r\n");
    state("size.server", one);
    state("size.client", two);
    mode("size.nowait", one, NOWAIT);
    mode("size.nowait", two, NOWAIT);
    wrn("size.server writes", one, "0123456789ab", 11);
    wrn("size.server writes", one, "0123456789ab", 10);
    wrn("size.client writes", two, "0123456789abcdefghijkl", 21);
    wrn("size.client writes", two, "0123456789abcdefghijkl", 20);
    shut(one);
    shut(two);
    /* 空きの無い名前を、向きの合わない権利で開く。 */
    one = server(N, 1, 0, 1, 16);
    two = client(N, GENERIC_WRITE, 0);
    three = client(N, GENERIC_READ, 0);
    three = client(N, GENERIC_WRITE, 0);
    (void)three;
    act("closing.disconnect", DISCONNECT, one);
    shut(two);
    shut(one);
    /* 待っている読みへ、置ける量を超える、待たない書き込み。 */
    one = server(N, DUPLEX, 0, 1, 4);
    two = client(N, READ_WRITE, 0);
    mode("part.nowait", two, NOWAIT);
    {
        Job *job = rd("part.read", one, 3);
        wr("part.write", two, "abcdefghij");
        later(job, "part.read done");
        pk("part.peek", one, 8);
    }
    /* 同じ端の呼び出しが待つ間に、その端を閉じる。 */
    {
        Job *job = rd("closed.read", two, 0);
        if (job->thread == NULL) {
            mode("closed.wait", two, 0);
            job = rd("closed.read", two, 3);
        }
        shut(two);
        rd("closed.other end", one, 20);
        shut(one);
        if (job->thread != NULL) {
            later(job, "closed.read done");
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    no_room(0);
    no_room(MESSAGE | READ_MESSAGE);
    full_nothing();
    cancels();
    leavers(FALSE);
    leavers(TRUE);
    leftover();
    nameless();
    sizes();
    ExitProcess(42);
}
