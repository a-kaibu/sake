/*
 * DirectShow の入れ物 (CLSID_MemoryAllocator) と標本 (IMediaSample2)、フィルタグラフの時計 (IReferenceClock) の測定 (体験版 47d8 の
 * BGI.exe の基底のクラスが使う)。番地と時計の時刻は書かず、境と前後だけを書く。
 */
#include "dsgraph.h"

IMPORT HANDLE WINAPI CreateSemaphoreA(void *security, LONG first, LONG most, LPCSTR name);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, SIZE_T stack, THREAD_START start, LPVOID parameter, DWORD flags, DWORD *id);

typedef struct { LONG buffers, bytes, align, prefix; } PROPS;
typedef HRESULT(WINAPI *GETBUFFER)(void *, void **, const TIME *, const TIME *, DWORD);

static void *allocator, *graph;

static void ask(LONG buffers, LONG bytes, LONG align, LONG prefix) {
    PROPS want, got;
    HRESULT hr;
    want.buffers = buffers; want.bytes = bytes; want.align = align; want.prefix = prefix;
    memset(&got, 0x55, sizeof got);
    hr = CALL3(allocator, 3, &want, &got);
    t(MAIN, "SetProperties"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "buffers", (DWORD)got.buffers); f(MAIN, "bytes", (DWORD)got.bytes); f(MAIN, "align", (DWORD)got.align); f(MAIN, "prefix", (DWORD)got.prefix);
    hr = CALL2(allocator, 4, &got);
    t(MAIN, " now"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "buffers", (DWORD)got.buffers); f(MAIN, "bytes", (DWORD)got.bytes); f(MAIN, "align", (DWORD)got.align); f(MAIN, "prefix", (DWORD)got.prefix); end(MAIN);
}
static void *take(const char *name, DWORD flags) {
    void *sample = (void *)0x55555555;
    HRESULT hr = ((GETBUFFER)SLOT(allocator, 7))(allocator, &sample, NULL, NULL, flags);
    t(MAIN, name); f(MAIN, "hr", (DWORD)hr); f(MAIN, "sample", sample == NULL ? 0 : sample == (void *)0x55555555 ? 2 : 1); end(MAIN);
    return hr == S_OK ? sample : NULL;
}
/* 一度も時刻を持たない標本の時刻の欄は、実機では塊の前の中身なので `timed` が FALSE なら書かない。 */
static void facts_of(void *sample, BOOL timed) {
    TIME from = 0x55, to = 0x55;
    void *type = (void *)0x55555555;
    BYTE *data = NULL;
    DWORD props[12], i;
    HRESULT hr;
    hr = CALL3(sample, 5, &from, &to); t(MAIN, " GetTime"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "from", from); f64(MAIN, "to", to);
    from = to = 0x55;
    hr = CALL3(sample, 17, &from, &to); t(MAIN, " GetMediaTime"); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "from", from); f64(MAIN, "to", to);
    t(MAIN, " now"); f(MAIN, "size", (DWORD)CALL1(sample, 4)); f(MAIN, "actual", (DWORD)CALL1(sample, 11)); f(MAIN, "sync", (DWORD)CALL1(sample, 7)); f(MAIN, "preroll", (DWORD)CALL1(sample, 9)); f(MAIN, "gap", (DWORD)CALL1(sample, 15));
    hr = CALL2(sample, 13, &type); f(MAIN, "type", (DWORD)hr); f(MAIN, "none", type == NULL);
    hr = CALL2(sample, 3, &data); f(MAIN, "pointer", (DWORD)hr); f(MAIN, "low", (DWORD)data & 15);
    if (type != NULL && hr == S_OK) { CoTaskMemFree(type); }
    memset(props, 0x55, sizeof props);
    f(MAIN, "props", (DWORD)CALL3(sample, 19, sizeof props, props));
    for (i = 0; i < 12; i++) {
        t(MAIN, ",");
        if (timed || i < 4 || i > 7) { x(MAIN, i == 9 || i == 10 ? props[i] != 0 : props[i]); }
    }
    end(MAIN);
}
static void facts(void *sample) { facts_of(sample, TRUE); }
/* 塊の大きさを `size`、中に書く大きさを `inside` にして SetProperties を呼ぶ。他の欄は決まった値。 */
static void change(void *sample, const char *name, DWORD size, DWORD inside, DWORD flags, LONG actual, BYTE *data, LONG room) {
    DWORD props[13];
    memset(props, 0, sizeof props);
    props[0] = inside; props[1] = 5; props[2] = flags; props[3] = (DWORD)actual;
    *(TIME *)&props[4] = 7; *(TIME *)&props[6] = 9; props[8] = 3; props[10] = (DWORD)data; props[11] = (DWORD)room;
    t(MAIN, "SetProperties "); res(name, CALL3(sample, 20, size, props));
    facts(sample);
}
static HANDLE begun;
static DWORD WINAPI waiter(void *unused) {
    void *sample = NULL;
    HRESULT hr;
    (void)unused;
    SetEvent(begun);
    hr = ((GETBUFFER)SLOT(allocator, 7))(allocator, &sample, NULL, NULL, 0);
    if (sample != NULL) { RELEASE(sample); }
    return (DWORD)hr;
}
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
/* 空きを待つスレッドの前で `then` をして、待ちの答えを書く。 */
static void waited(const char *name, void (*then)(void *), void *arg) {
    HANDLE thread;
    DWORD code = 0;
    begun = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    WaitForSingleObject(begun, INFINITE);
    Sleep(50);
    then(arg);
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    res(name, (HRESULT)code);
    CloseHandle(thread);
    CloseHandle(begun);
}
static void let_go(void *sample) { res(" release", RELEASE(sample)); }
static void decommit(void *unused) { (void)unused; res(" Decommit", CALL1(allocator, 6)); }

static void samples(void) {
    static const GUID CALLBACKS = STREAM_IID(0x379a0cf0u);
    void *a, *b, *other = NULL;
    TIME from = 1000, to = 2000;
    MEDIA type;
    DWORD props[12];
    BYTE *data = NULL, *again = NULL;
    res("CoCreateInstance", CoCreateInstance(&CLSID_ALLOCATOR, NULL, 1, &IID_ALLOCATOR, &allocator));
    res("IUnknown", CALL3(allocator, 0, &IID_UNKNOWN, &other)); RELEASE(other);
    res("IPin", CALL3(allocator, 0, &IID_PIN, &other)); f(MAIN, "out", (DWORD)other); end(MAIN);
    res("callbacks", CALL3(allocator, 0, &CALLBACKS, &other));
    ask(0, 0, 0, 0); ask(1, 100, 0, 0); ask(1, 100, 3, 0); ask(1, 0, 1, 0); ask(0, 100, 1, 0); ask(-1, 100, 1, 0); ask(2, 100, 16, 0); ask(2, 100, 4, 6); ask(2, 100, 1, 0);
    take("before Commit", 0);
    res("Decommit", CALL1(allocator, 6));
    res("Commit", CALL1(allocator, 5));
    res("Commit", CALL1(allocator, 5));
    ask(3, 200, 1, 0);
    a = take("first", 0);
    facts_of(a, FALSE);
    b = take("second", 0);
    take("none left", 4);
    CALL2(a, 3, &data); CALL2(b, 3, &again);
    t(MAIN, "apart"); f(MAIN, "bytes", again - data); end(MAIN);
    res("SetTime", CALL3(a, 6, &from, &to)); facts(a);
    res("SetTime end none", CALL3(a, 6, &from, NULL)); facts(a);
    res("SetTime start none", CALL3(a, 6, NULL, &to)); facts(a);
    res("SetTime none", CALL3(a, 6, NULL, NULL));
    res("SetMediaTime", CALL3(a, 18, &from, &to)); facts(a);
    res("SetMediaTime none", CALL3(a, 18, NULL, NULL));
    res("SetSyncPoint", CALL2(a, 8, 1)); res("SetPreroll", CALL2(a, 10, 1)); res("SetDiscontinuity", CALL2(a, 16, 1)); facts(a);
    res("SetSyncPoint", CALL2(a, 8, 0)); res("SetPreroll", CALL2(a, 10, 0)); res("SetDiscontinuity", CALL2(a, 16, 0));
    res("SetActual 50", CALL2(a, 12, 50)); res("SetActual 101", CALL2(a, 12, 101)); res("SetActual -1", CALL2(a, 12, -1)); facts(a);
    memset(&type, 0, sizeof type); type.major = TYPE_VIDEO; type.fixed = TRUE;
    res("SetMediaType", CALL2(a, 14, &type)); facts(a);
    res("SetMediaType same", CALL2(a, 14, &type));
    res("SetMediaType none", CALL2(a, 14, NULL)); facts(a);
    change(a, "other buffer", 48, 48, 0, 60, again, 100);
    change(a, "other room", 48, 48, 0, 60, data, 99);
    change(a, "long", 48, 48, 0, 101, NULL, 0);
    change(a, "all", 48, 48, 0x117, 60, data, 100);
    change(a, "no buffer", 48, 48, 0, 70, NULL, 0);
    change(a, "stop only", 48, 48, 0x100, 60, data, 100);
    change(a, "media time", 48, 48, 0x20, 60, data, 100);
    change(a, "unknown flag", 48, 48, 0x4000, 60, data, 100);
    change(a, "flags alone", 12, 48, 0x4, 1, NULL, 0);
    change(a, "small inside", 48, 12, 0x2, 1, NULL, 0);
    change(a, "start alone", 24, 48, 0x10, 80, NULL, 0);
    change(a, "start and stop flags", 24, 48, 0x110, 80, NULL, 0);
    change(a, "nothing", 4, 4, 0x1, 1, NULL, 0);
    change(a, "too big", 52, 52, 0x1, 1, NULL, 0);
    change(a, "too big inside", 48, 52, 0x1, 1, NULL, 0);
    res("SetProperties NULL", CALL3(a, 20, 48, NULL));
    change(a, "back", 48, 48, 0, 50, data, 100);
    memset(props, 0x55, sizeof props);
    res("GetProperties 8", CALL3(a, 19, 8, props));
    facts_of(b, FALSE);
    res("AddRef", (HRESULT)ADDREF(a)); res("Release", (HRESULT)RELEASE(a));
    waited("waited for release", let_go, a);
    a = take("again", 0);
    facts(a);
    waited("waited for Decommit", decommit, NULL);
    ask(2, 100, 1, 0);
    res("Commit", CALL1(allocator, 5));
    decommit(NULL);
    res("Release", (HRESULT)RELEASE(a)); res("Release", (HRESULT)RELEASE(b));
    ask(1, 40, 1, 0);
    res("Commit", CALL1(allocator, 5));
    a = take("after", 0); facts_of(a, FALSE);
    decommit(NULL);
    res("allocator Release", (HRESULT)RELEASE(allocator));
    res("sample Release", (HRESULT)RELEASE(a));
}

typedef HRESULT(WINAPI *ADVISE)(void *, TIME, TIME, HANDLE, DWORD *);
static void *timer;
static DWORD advise(const char *name, int slot, TIME base, TIME stream, HANDLE handle) {
    DWORD cookie = 0;
    HRESULT hr = ((ADVISE)SLOT(timer, slot))(timer, base, stream, handle, &cookie);
    t(MAIN, name); f(MAIN, "hr", (DWORD)hr); f(MAIN, "cookie", cookie != 0); end(MAIN);
    return cookie;
}
/* 無いファイルの RenderFile: 無いディレクトリ、名前に使えない文字、長すぎる名前。BGI.exe は ANSI の文字列をワイド文字の名前として渡す。 */
static void missing(const char *what, const WCH *name) {
    HRESULT hr;
    SetLastError(77);
    hr = ((HRESULT(WINAPI *)(void *, const WCH *, const WCH *))SLOT(graph, 13))(graph, name, NULL);
    t(MAIN, what); f(MAIN, "hr", (DWORD)hr); f(MAIN, "error", GetLastError()); end(MAIN);
}
static void names(void) {
    static WCH longest[401];
    int i;
    missing("RenderFile file", L"SakeNone");
    missing("RenderFile empty", L"");
    missing("RenderFile directory", L"SakeNone\\SakeNone.mpg");
    missing("RenderFile deep", L"SakeNone\\SakeNone\\SakeNone");
    missing("RenderFile star", L"SakeNone*");
    missing("RenderFile bar", L"SakeNone|");
    missing("RenderFile kanji", L"\x4344\x6f4d\x6976\x5265");
    for (i = 0; i < 250; i++) { longest[i] = 'n'; }
    missing("RenderFile 250", longest);
    for (i = 0; i < 300; i++) { longest[i] = 'n'; }
    missing("RenderFile 300", longest);
    for (i = 0; i < 400; i++) { longest[i] = 0x6f4d; }
    missing("RenderFile 400", longest);
}
static void clocks(void) {
    void *filter = NULL;
    TIME now = 0, later = 0;
    HANDLE event_handle = CreateEventA(NULL, FALSE, FALSE, NULL), semaphore = CreateSemaphoreA(NULL, 0, 100, NULL);
    DWORD cookie, i;
    BOOL early = FALSE;
    res("CoCreateInstance", CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &graph));
    res("IMediaFilter", CALL3(graph, 0, &IID_MEDIA_FILTER, &filter));
    res("GetSyncSource", CALL2(filter, 9, &timer)); f(MAIN, "none", timer == NULL); end(MAIN);
    res("SetDefaultSyncSource", CALL1(graph, 10));
    res("GetSyncSource", CALL2(filter, 9, &timer)); f(MAIN, "none", timer == NULL); end(MAIN);
    res("GetTime", CALL2(timer, 3, &now)); Sleep(20); CALL2(timer, 3, &later);
    t(MAIN, "later"); f(MAIN, "more", later - now >= 100000); f(MAIN, "much", later - now > 20000000); end(MAIN);
    cookie = advise("past", 4, now, -500000, event_handle);
    res(" waited", (HRESULT)WaitForSingleObject(event_handle, 2000)); res(" Unadvise", CALL2(timer, 6, cookie));
    CALL2(timer, 3, &now);
    cookie = advise("soon", 4, now, 500000, event_handle);
    res(" waited", (HRESULT)WaitForSingleObject(event_handle, 2000)); CALL2(timer, 3, &later); early = later - now < 490000;
    f(MAIN, "early", (DWORD)early); end(MAIN); res(" Unadvise", CALL2(timer, 6, cookie));
    cookie = advise("far", 4, now, 600000000, event_handle);
    res(" waited", (HRESULT)WaitForSingleObject(event_handle, 50)); res(" Unadvise", CALL2(timer, 6, cookie)); res(" Unadvise", CALL2(timer, 6, cookie));
    advise("zero", 4, 0, 0, event_handle); advise("negative", 4, 5, -10, event_handle); advise("endless", 4, now, 0x7fffffffffffffffll, event_handle);
    CALL2(timer, 3, &now);
    cookie = advise("periodic", 5, now, 200000, semaphore);
    for (i = 0; i < 3; i++) { res(" waited", (HRESULT)WaitForSingleObject(semaphore, 2000)); }
    res(" Unadvise", CALL2(timer, 6, cookie));
    advise("period zero", 5, now, 0, semaphore); advise("period before", 5, -1, 200000, semaphore);
    RELEASE(timer); RELEASE(filter);
    names();
    res("graph released", (HRESULT)RELEASE(graph));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(&guard);
    CoInitialize(NULL);
    samples();
    clocks();
    CoUninitialize();
    flush_all();
    ExitProcess(42);
}
