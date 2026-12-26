/*
 * DirectShow の MIDI のグラフの終わりの知らせ (IMediaEventEx の GetEventHandle・GetEvent・FreeEventParams・SetNotifyWindow・
 * SetNotifyFlags・GetNotifyFlags・CancelDefaultHandling) の測定。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

#define MARK 1234u
#define FILL 0xCCCCCCCCu
#define INFINITE 0xFFFFFFFFu
#define STATE_INTERMEDIATE 0x00040237u

#define DS(first) {first, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
static const GUID CLSID_GRAPH = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_BUILDER = DS(0x56a868a9);
static const GUID IID_CONTROL = DS(0x56a868b1);
static const GUID IID_EVENT = DS(0x56a868b6);
static const GUID IID_AUDIO = DS(0x56a868b3);

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

typedef HRESULT(WINAPI *F1)(void *self);
typedef HRESULT(WINAPI *F2)(void *self, DWORD value);
typedef HRESULT(WINAPI *F3)(void *self, const void *first, const void *second);
typedef HRESULT(WINAPI *FG)(void *self, DWORD *out);
typedef HRESULT(WINAPI *FW)(void *self, DWORD milliseconds, DWORD *out);
typedef HRESULT(WINAPI *NW)(void *self, HWND window, DWORD message, DWORD data);

/* object の表の index 番目の方法。 */
static void *method(void *object, int index) { return (*(void ***)object)[index]; }

static void *graph;
static void *control;
static void *event;
static void *audio;

/* 答えと最後のエラーを一行に書く (改行はしない)。 */
static void answer(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
}

static void result(const char *name, HRESULT hr) {
    answer(name, hr);
    put("\r\n");
}

typedef HRESULT(WINAPI *GE)(void *self, DWORD *code, DWORD *first, DWORD *second, DWORD timeout);
typedef HRESULT(WINAPI *GH)(void *self, HANDLE *handle);
typedef HRESULT(WINAPI *FF)(void *self, DWORD code, DWORD first, DWORD second);
typedef HRESULT(WINAPI *DH)(void *self, DWORD code);

static DWORD release(void *object) { return (DWORD)((F1)method(object, 2))(object); }

static void run(const char *name) {
    SetLastError(MARK);
    result(name, ((F1)method(control, 7))(control));
    /* EC_PAUSED は切り替えを進めるスレッドが後から並べるので、並び終えるまで待つ。 */
    Sleep(200);
}

static void pause(const char *name) {
    SetLastError(MARK);
    result(name, ((F1)method(control, 8))(control));
    /* EC_PAUSED は切り替えを進めるスレッドが後から並べるので、並び終えるまで待つ。 */
    Sleep(200);
}

static void stop(const char *name) {
    SetLastError(MARK);
    result(name, ((F1)method(control, 9))(control));
}

static void write_file(const char *name, const unsigned char *data, DWORD size) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, data, size, &written, NULL);
    CloseHandle(file);
}

static void open_graph(void) {
    CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &graph);
    ((F3)method(graph, 0))(graph, &IID_CONTROL, &control);
    ((F3)method(graph, 0))(graph, &IID_EVENT, &event);
    ((F3)method(graph, 0))(graph, &IID_AUDIO, &audio);
}

static void close_graph(void) {
    release(audio);
    release(event);
    release(control);
    SetLastError(MARK);
    result("close", (HRESULT)release(graph));
}

static void render(const char *name, const unsigned short *file) {
    SetLastError(MARK);
    result(name, ((F3)method(graph, 13))(graph, file, NULL));
}

/* 480 刻み (初めのテンポで 0.5 秒) の後の音量の制御。 */
#define HALF 0x83, 0x60, 0xb0, 7, 100
#define END 0, 0xff, 0x2f, 0
#define HEAD(format, count, high, low) 'M', 'T', 'h', 'd', 0, 0, 0, 6, 0, format, 0, count, high, low
#define TRACK(size) 'M', 'T', 'r', 'k', 0, 0, 0, size

static const unsigned char SONG[] = {HEAD(0, 1, 1, 0xe0), TRACK(9), HALF, END};
/* 8 秒の曲 (鳴っている途中の待ちを、終わりに着かずに測る)。 */
static const unsigned char LONG_SONG[] = {HEAD(0, 1, 1, 0xe0), TRACK(9), 0xbc, 0x00, 0xb0, 7, 100, END};

static HANDLE handle;

/* イベントのハンドルが立っているか。 */
static void signaled(const char *name) { line(name, WaitForSingleObject(handle, 0)); }

/* 列の知らせを全て取り出して書く。終わりの知らせが来るか、空になるまで。 */
static void events(const char *name, DWORD timeout) {
    DWORD i;
    put(name);
    put("\r\n");
    if (handle != NULL) {
        signaled("  signaled.before");
    }
    for (i = 0; i < 12; i++) {
        DWORD code = FILL, first = FILL, second = FILL;
        HRESULT hr;
        SetLastError(MARK);
        hr = ((GE)method(event, 8))(event, &code, &first, &second, timeout);
        answer("  get", hr);
        put(" code=");
        put_hex(code);
        put(" first=");
        put_hex(first);
        put(" second=");
        put_hex(second);
        put("\r\n");
        if (hr != 0) {
            break;
        }
        SetLastError(MARK);
        result("  free", ((FF)method(event, 12))(event, code, first, second));
        if (code == 1) {
            break;
        }
    }
    signaled("  signaled");
}

static void handles(void) {
    put("[handle]\r\n");
    handle = NULL;
    SetLastError(MARK);
    result("handle", ((GH)method(event, 7))(event, &handle));
    line("handle.null", handle == NULL);
    signaled("signaled.new");
}

static HWND window;
#define NOTIFY (WM_APP + 7)

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 1 秒の間に届いた知らせのメッセージを書く。 */
static void messages(const char *name) {
    MSG msg;
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < 20; i++) {
        Sleep(50);
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == NOTIFY) {
                line("  message.window", msg.hwnd == window);
                line("  wparam", msg.wparam);
                line("  lparam", (DWORD)msg.lparam);
            }
            DispatchMessageA(&msg);
        }
    }
}

static const unsigned short FILE_NAME[] = {'g', 'e', '.', 'm', 'i', 'd', 0};
static const unsigned short LONG_NAME[] = {'g', 'l', '.', 'm', 'i', 'd', 0};

static void plain(void) {
    put("[plain]\r\n");
    open_graph();
    handles();
    events("empty", 0);
    events("empty.timeout", 30);
    render("render", FILE_NAME);
    events("rendered", 100);
    run("run");
    events("running", 0);
    events("to_end", 3000);
    events("after", 100);
    stop("stop");
    events("stopped", 100);
    run("run");
    events("again", 3000);
    pause("pause");
    events("paused", 100);
    run("resume");
    events("resumed", 3000);
    stop("stop");
    events("stopped2", 100);
    close_graph();
}

static void flags(void) {
    DWORD word = FILL;
    put("[flags]\r\n");
    open_graph();
    handles();
    SetLastError(MARK);
    result("get_flags", ((FG)method(event, 15))(event, &word));
    line("  flags", word);
    SetLastError(MARK);
    result("set_flags.1", ((F2)method(event, 14))(event, 1));
    word = FILL;
    result("get_flags", ((FG)method(event, 15))(event, &word));
    line("  flags", word);
    render("render", FILE_NAME);
    run("run");
    events("no_notify", 3000);
    stop("stop");
    SetLastError(MARK);
    result("set_flags.2", ((F2)method(event, 14))(event, 2));
    SetLastError(MARK);
    result("set_flags.0", ((F2)method(event, 14))(event, 0));
    events("drain", 0);
    stop("stop");
    close_graph();
}

static void complete(const char *name, DWORD milliseconds) {
    DWORD code = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = ((FW)method(event, 9))(event, milliseconds, &code);
    answer(name, hr);
    line(" code", code);
}

/* 列に知らせを残したまま止める・待つ、止まった所からの一時停止。 */
static void mix(void) {
    put("[mix]\r\n");
    open_graph();
    handles();
    render("render", FILE_NAME);
    pause("pause_stopped");
    events("after_pause_stopped", 100);
    run("run_paused");
    events("after_run_paused", 3000);
    stop("stop");
    run("run");
    Sleep(100);
    stop("stop_with_events");
    events("after_stop", 100);
    run("run");
    Sleep(1000);
    stop("stop_after_end");
    events("after_stop_after_end", 100);
    run("run");
    complete("wait_completion", INFINITE);
    events("after_wait", 100);
    complete("wait_again", 0);
    stop("stop");
    run("run");
    events("take_end", 3000);
    complete("wait_after_get", 0);
    close_graph();
    /* 鳴っている途中の待ちは、長い曲の新しいグラフで測る。0 ミリ秒の待ちは出来事を一つだけ取り出す。 */
    open_graph();
    handles();
    render("render", LONG_NAME);
    run("run");
    complete("poll_of_two", 0);
    events("after_poll_of_two", 0);
    pause("pause");
    run("run");
    pause("pause");
    run("run");
    pause("pause");
    complete("poll_paused", 0);
    complete("wait_paused", 30);
    events("after_paused", 0);
    run("run");
    pause("pause");
    run("run");
    pause("pause");
    run("run");
    complete("poll_of_two_paused_events", 0);
    events("after_poll_of_two_paused_events", 0);
    pause("pause");
    run("run");
    pause("pause");
    run("run");
    complete("wait_running", 30);
    events("after_wait_running", 0);
    stop("stop");
    stop("stop_again");
    events("after_stop_long", 0);
    close_graph();
}

static void notify(void) {
    put("[notify]\r\n");
    open_graph();
    handles();
    SetLastError(MARK);
    result("set", ((NW)method(event, 13))(event, window, NOTIFY, 0x1234));
    render("render", FILE_NAME);
    messages("rendered");
    run("run");
    messages("running");
    events("drain", 0);
    stop("stop");
    messages("stopped");
    events("drain", 0);
    SetLastError(MARK);
    result("set_null", ((NW)method(event, 13))(event, NULL, 0, 0));
    run("run");
    messages("no_window");
    events("drain", 100);
    close_graph();
    open_graph();
    handles();
    render("render", FILE_NAME);
    run("run");
    Sleep(1000);
    put("late\r\n");
    result("set_late", ((NW)method(event, 13))(event, window, NOTIFY, 0x99));
    messages("late.messages");
    close_graph();
}

void entry(void) {
    static WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("initialize", (DWORD)CoInitialize(NULL));
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeGraphEvent";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeGraphEvent", "events", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    write_file("ge.mid", SONG, sizeof SONG);
    write_file("gl.mid", LONG_SONG, sizeof LONG_SONG);
    {
        DWORD code;
        open_graph();
        ((F3)method(graph, 13))(graph, FILE_NAME, NULL);
        ((F1)method(control, 7))(control);
        ((FW)method(event, 9))(event, INFINITE, &code);
        release(audio);
        release(event);
        release(control);
        release(graph);
    }
    plain();
    flags();
    mix();
    notify();
    DeleteFileA("ge.mid");
    DeleteFileA("gl.mid");
    line("done", 1);
    CoUninitialize();
    ExitProcess(42);
}
