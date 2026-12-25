/*
 * 映像の描き手がグラフから外れるときに IMediaEventSink::Notify へ送る EC_WINDOW_DESTROYED (0x15) のゲスト (体験版 47d8)。
 * BGI.exe が静的に持つ描き手の基底のクラス (CBaseVideoRenderer::JoinFilterGraph) は、グラフから外されるときに自分を渡して送る。
 * グラフを持ったまま送ったときの答え・知らせ・参照の数と、解放のときに外す順と、その途中で送ったときの答えを書く。フィルタの NULL は Windows が
 * 確かめずに読んで落ちる (日本語版 Windows 実機) ので送らない。
 */
#include "dsscene.h"

static PART source, video;
static void *leaving; /* 外される前のグラフの口。JoinFilterGraph(NULL) で使う。 */

static BOOL rgb(const MEDIA *type) { return same(&type->major, &TYPE_VIDEO) && same(&type->sub, &SUB_RGB24) && same(&type->format, &FORMAT_VIDEO); }

/* `filter` を渡して送り、答え・最後のエラー・増えた参照の数を書く。 */
static void gone(const char *name, void *sink, void *filter) {
    LONG before = video.refs;
    HRESULT hr;
    SetLastError(1234);
    hr = CALL4(sink, 3, EC_WINDOW_DESTROYED, filter, 0);
    t(MAIN, name); f(MAIN, "hr", (DWORD)hr); f(MAIN, "error", GetLastError()); f(MAIN, "kept", (DWORD)(video.refs - before)); end(MAIN);
}
static HRESULT WINAPI joining(void *self, void *to, const WCH *name) {
    if (to == NULL && leaving != NULL) { gone(" leaving", leaving, &video.face[FILTER]); }
    leaving = NULL;
    return join(self, to, name);
}
/* 溜まったメッセージを配り、知らせのメッセージの数を書く。 */
static void heard(void) {
    DWORD from = GetTickCount(), before = notices;
    while (GetTickCount() - from < 300) { pump(); }
    f(MAIN, "messages", notices - before); end(MAIN);
    drain();
}
/* 解放までに済ませること: 源も足す・時計を決める・源とつなぐ・用意まで (Pause) 進める・終わりまで流す。 */
#define WITH_SOURCE 1u
#define WITH_CLOCK 2u
#define CONNECTED 4u
#define PREPARED 8u
#define PLAYED 16u
static void scene(const char *name, DWORD done) {
    static void *table[sizeof filter_table / sizeof filter_table[0]];
    DWORD i;
    say(name);
    for (i = 0; i < sizeof table / sizeof table[0]; i++) { table[i] = filter_table[i]; }
    table[13] = (void *)joining;
    prepare(&source, "source", SOURCE);
    prepare(&video, "video", VIDEO);
    video.accepts = rgb;
    video.paced = TRUE;
    video.face[FILTER].table = table;
    open_graph();
    res("AddFilter video", CALL3(graph, 3, &video.face[FILTER], L"Movie Renderer"));
    leaving = video.sink;
    res("SetNotifyWindow", CALL4(event, 13, window, WM_GRAPH, 0x77));
    gone("Notify", video.sink, &video.face[FILTER]);
    heard();
    gone("Notify again", video.sink, &video.face[FILTER]);
    heard();
    if ((done & WITH_CLOCK) != 0) { res("SetDefaultSyncSource", CALL1(graph, 10)); heard(); }
    if ((done & WITH_SOURCE) != 0) { res("AddFilter source", CALL3(graph, 3, &source.face[FILTER], NULL)); }
    if ((done & CONNECTED) != 0) {
        res("Render", CALL2(graph, 12, &source.face[PIN]));
        gone("Notify connected", video.sink, &video.face[FILTER]);
        heard();
    }
    if ((done & PREPARED) != 0) { res("Pause", CALL1(control, 8)); settle(); heard(); }
    if ((done & PLAYED) != 0) {
        res("Run", CALL1(control, 7));
        settle();
        until_finished();
        settle();
    }
    if ((done & (PREPARED | PLAYED)) != 0) { res("Stop", CALL1(control, 9)); settle(); heard(); }
    close_graph();
    retire(&video);
    retire(&source);
    flush_all();
}

void entry(void) {
    HANDLE resource = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(&guard);
    movie = LockResource(LoadResource(NULL, resource));
    movie_size = SizeofResource(NULL, resource);
    only_accepted = TRUE;
    make_window();
    res("CoInitialize", CoInitialize(NULL));
    scene("---- never connected", 0);
    scene("---- a clock", WITH_CLOCK);
    scene("---- two", WITH_SOURCE);
    scene("---- connected", WITH_SOURCE | CONNECTED);
    scene("---- connected with a clock", WITH_SOURCE | WITH_CLOCK | CONNECTED);
    scene("---- prepared", WITH_SOURCE | CONNECTED | PREPARED);
    scene("---- prepared, then the movie", WITH_SOURCE | CONNECTED | PREPARED | PLAYED);
    scene("---- after the movie", WITH_SOURCE | CONNECTED | PLAYED);
    scene("---- after the movie with a clock", WITH_SOURCE | WITH_CLOCK | CONNECTED | PLAYED);
    CoUninitialize();
    ExitProcess(42);
}
