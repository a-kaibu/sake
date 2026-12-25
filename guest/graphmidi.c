/*
 * DirectShow のフィルタグラフで MIDI のファイルを鳴らす縦の測定: 照会、RenderFile の答え (無い・空・壊れたファイル、RMID)、再生・
 * 一時停止・停止の答えと状態、終わりの待ち (時間切れ、終わりの知らせは一度、途中で止めた後と一時停止の後の長さ)、音量と釣り合い、
 * 待つ間に列に入ったメッセージ。各呼び出しの前に最後のエラーを 1234 にする。
 *
 * 曲は音量の制御とテンポだけで、音符を持たない (実機で音を出さない)。時間は、終わりが早すぎず遅すぎないことだけを書く。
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
static const GUID IID_EVENTEX = DS(0x56a868c0);
static const GUID IID_AUDIO = DS(0x56a868b3);
static const GUID IID_DISPATCH = {0x00020400, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};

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

/* 照会し、答えと、NULL を書いたかを書く。 */
static void *query(const char *name, void *object, const GUID *iid) {
    void *got = (void *)FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = ((F3)method(object, 0))(object, iid, &got);
    answer(name, hr);
    line(" null", got == NULL);
    return hr == 0 ? got : NULL;
}

static DWORD release(void *object) { return (DWORD)((F1)method(object, 2))(object); }

/* 状態の切り替えが済むまで繰り返し問うた状態。再生の始めは、待ち時間を渡しても切り替えの途中の答えがすぐ返る。 */
static void state(const char *name) {
    DWORD word;
    DWORD tries = 0;
    HRESULT hr;
    for (;;) {
        word = FILL;
        SetLastError(MARK);
        hr = ((FW)method(control, 10))(control, 0, &word);
        if ((DWORD)hr != STATE_INTERMEDIATE || tries == 200) {
            break;
        }
        tries++;
        Sleep(5);
    }
    answer(name, hr);
    line(" state", word);
}

static void wait(const char *name, DWORD milliseconds) {
    DWORD code = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = ((FW)method(event, 9))(event, milliseconds, &code);
    answer(name, hr);
    line(" code", code);
}

/* 終わりまで待ち、started から数えて milliseconds より早くなく、二秒より遅れないかを書く。 */
static void finish(const char *name, DWORD started, DWORD milliseconds) {
    DWORD took;
    wait(name, INFINITE);
    took = GetTickCount() - started;
    line("  not_early", took + 32 >= milliseconds);
    line("  not_late", took < milliseconds + 2000);
}

static void run(const char *name) {
    SetLastError(MARK);
    result(name, ((F1)method(control, 7))(control));
}

static void pause(const char *name) {
    SetLastError(MARK);
    result(name, ((F1)method(control, 8))(control));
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
static const unsigned char LONG_SONG[] = {HEAD(0, 1, 1, 0xe0), TRACK(14), HALF, HALF, END};
static const unsigned char RMID[] = {'R', 'I', 'F', 'F', 44, 0, 0, 0, 'R', 'M', 'I', 'D', 'd', 'a', 't', 'a', 31, 0, 0, 0, HEAD(0, 1, 1, 0xe0), TRACK(9), HALF, END, 0};
/* 終わりの印までの空きだけのトラック。 */
static const unsigned char SILENT[] = {HEAD(0, 1, 1, 0xe0), TRACK(5), 0x83, 0x60, 0xff, 0x2f, 0};
static const unsigned char NO_END[] = {HEAD(0, 1, 1, 0xe0), TRACK(5), HALF};
static const unsigned char SHORT_COUNT[] = {HEAD(1, 2, 1, 0xe0), TRACK(9), HALF, END};
static const unsigned char BAD_TEMPO[] = {HEAD(0, 1, 1, 0xe0), TRACK(10), 0, 0xff, 0x51, 2, 7, 0xa1, END};
static const unsigned char NO_STATUS[] = {HEAD(0, 1, 1, 0xe0), TRACK(7), 0, 7, 100, END};

/* 読めないファイル data を、新しいグラフで読み込ませる。 */
static void refused(const char *name, const unsigned char *data, DWORD size) {
    write_file("graphmidi.mid", data, size);
    open_graph();
    render(name, L"graphmidi.mid");
    state("  after");
    close_graph();
}

static void faces(void) {
    void *first;
    void *second;
    put("[faces]\r\n");
    first = query("event", graph, &IID_EVENT);
    second = query("eventex", graph, &IID_EVENTEX);
    line("event.same", first == second && first == event);
    line("event.released", release(first));
    line("eventex.released", release(second));
    first = query("audio", event, &IID_AUDIO);
    line("audio.same", first == audio);
    line("audio.is_event", first == event);
    line("audio.released", release(first));
    query("dispatch", audio, &IID_DISPATCH);
}

/* IBasicAudio の方法 index を呼ぶ。 */
static void put_value(const char *name, int index, DWORD value) {
    SetLastError(MARK);
    result(name, ((F2)method(audio, index))(audio, value));
}

static void read_value(const char *name, int index, DWORD *out_word) {
    HRESULT hr;
    SetLastError(MARK);
    hr = ((FG)method(audio, index))(audio, out_word);
    answer(name, hr);
    line(" value", out_word == NULL ? 0 : *out_word);
}

static void volumes(void) {
    static const DWORD VALUES[] = {0xffffffffu, 0xffffd8f0u, 0xffffd8efu, 1, 0x80000000u, 0x7fffffffu, 0};
    DWORD word = FILL;
    int i;
    read_value("volume", 8, &word);
    for (i = 0; i < 7; i++) {
        put_value("volume.put", 7, VALUES[i]);
        word = FILL;
        read_value("  volume", 8, &word);
    }
    word = FILL;
    read_value("balance", 10, &word);
    put_value("balance.put", 9, 0);
    put_value("balance.right", 9, 100);
}

static void empty(void) {
    put("[empty]\r\n");
    open_graph();
    state("state");
    wait("wait", 0);
    stop("stop");
    volumes();
    render("null", NULL);
    render("missing", L"graphmidi-none.mid");
    faces();
    close_graph();
}

static void broken(void) {
    put("[broken]\r\n");
    refused("empty", SONG, 0);
    refused("no_end", NO_END, sizeof NO_END);
    refused("short_count", SHORT_COUNT, sizeof SHORT_COUNT);
    refused("bad_tempo", BAD_TEMPO, sizeof BAD_TEMPO);
    refused("no_status", NO_STATUS, sizeof NO_STATUS);
    refused("cut", SONG, sizeof SONG - 2);
    refused("header", SONG, 10);
}

/* 音源を読み込ませておく。プロセスの初めの再生は、終わりが機械の遅さだけ遅れる (2026-12-23 の CI の Windows で二秒を超えた)。 */
static void warm(void) {
    DWORD code;
    write_file("graphmidi.mid", SONG, sizeof SONG);
    open_graph();
    ((F3)method(graph, 13))(graph, L"graphmidi.mid", NULL);
    ((F1)method(control, 7))(control);
    ((FW)method(event, 9))(event, INFINITE, &code);
    release(audio);
    release(event);
    release(control);
    release(graph);
}

static void playing(void) {
    DWORD started;
    put("[playing]\r\n");
    write_file("graphmidi.mid", SONG, sizeof SONG);
    open_graph();
    render("render", L"graphmidi.mid");
    line("deleted", (DWORD)DeleteFileA("graphmidi.mid"));
    volumes();
    state("rendered");
    wait("rendered.wait", 0);
    stop("rendered.stop");
    started = GetTickCount();
    run("run");
    state("running");
    run("run.again");
    wait("running.poll", 0);
    wait("running.timeout", 50);
    SetLastError(MARK);
    result("state.null", ((FW)method(control, 10))(control, 0, NULL));
    SetLastError(MARK);
    result("volume.null", ((FG)method(audio, 8))(audio, NULL));
    finish("finish", started, 500);
    state("finished");
    wait("finished.wait", 0);
    /* 終わりの後は、止めても一時停止しても、次の再生がすぐ終わる。 */
    stop("stop");
    state("stopped");
    wait("stopped.wait", 0);
    stop("stop.again");
    run("rerun");
    wait("rerun.finish", INFINITE);
    pause("pause");
    state("paused");
    wait("paused.wait", 0);
    pause("pause.again");
    run("resume");
    wait("resume.finish", INFINITE);
    close_graph();
}

static void middle(void) {
    DWORD started;
    put("[middle]\r\n");
    write_file("graphmidi.mid", LONG_SONG, sizeof LONG_SONG);
    open_graph();
    render("render", L"graphmidi.mid");
    pause("pause");
    state("paused");
    wait("paused.wait", 0);
    run("run");
    Sleep(500);
    /* 途中で止めた次の再生は、初めからの長さ。 */
    stop("stop");
    wait("stopped.wait", 0);
    started = GetTickCount();
    run("restart");
    finish("whole", started, 1000);
    close_graph();

    open_graph();
    render("render", L"graphmidi.mid");
    started = GetTickCount();
    run("run");
    Sleep(300);
    pause("pause");
    state("paused");
    Sleep(500);
    wait("paused.wait", 0);
    run("resume");
    finish("paused", started, 1500);
    close_graph();

    /* 鳴っている途中の解放。 */
    open_graph();
    render("render", L"graphmidi.mid");
    run("run");
    close_graph();
}

static void kinds(void) {
    DWORD started;
    put("[kinds]\r\n");
    write_file("graphmidi.dat", RMID, sizeof RMID);
    open_graph();
    render("rmid", L"graphmidi.dat");
    started = GetTickCount();
    run("run");
    finish("rmid", started, 500);
    close_graph();
    DeleteFileA("graphmidi.dat");
    write_file("graphmidi.mid", SILENT, sizeof SILENT);
    open_graph();
    render("silent", L"graphmidi.mid");
    run("run");
    wait("silent", INFINITE);
    close_graph();
}

/* 列に残ったメッセージを取り出して書く。 */
static void drain(void) {
    UINT unblock = RegisterWindowMessageA("AMUnblock");
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        put("  queued");
        line(" message", msg.message == unblock ? 1u : msg.message);
        line("    window", msg.hwnd != NULL);
        line("    wparam", msg.wparam);
        line("    lparam", (DWORD)msg.lparam);
    }
}

static void queued(void) {
    MSG msg;
    put("[queued]\r\n");
    write_file("graphmidi.mid", LONG_SONG, sizeof LONG_SONG);
    PeekMessageA(&msg, NULL, 0, 0, PM_NOREMOVE);
    open_graph();
    render("render", L"graphmidi.mid");
    drain();
    run("run");
    wait("nothing", 50);
    drain();
    PostMessageA(NULL, WM_APP, 1, 2);
    wait("poll", 0);
    wait("waiting", 50);
    wait("again", 50);
    drain();
    wait("drained", 50);
    drain();
    close_graph();
    DeleteFileA("graphmidi.mid");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("initialize", (DWORD)CoInitialize(NULL));
    empty();
    broken();
    warm();
    playing();
    middle();
    kinds();
    queued();
    CoUninitialize();
    ExitProcess(42);
}
