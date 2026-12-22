/* DirectShow のゲストに共通の筋書き: グラフを作り、知らせを読み、面を放す。 */
#ifndef SAKE_GUEST_DSSCENE_H
#define SAKE_GUEST_DSSCENE_H
#include "dsparts.h"

#define WM_GRAPH 0x8001u
#define EC_COMPLETE 1
#define EC_WINDOW_DESTROYED 0x15

static void *graph, *control, *event, *seeking, *audio;
static HWND window;
static DWORD notices;  /* グラフの知らせのメッセージの数。 */
static BOOL finished;  /* EC_COMPLETE を受け取ったか。 */

/* 溜まった知らせを読む。EC_COMPLETE の二つ目と EC_WINDOW_DESTROYED の一つ目の引数は、フィルタの番地なので 0 かどうかだけを書く。 */
static void drain(void) {
    for (;;) {
        LONG code = 0x55555555, a = 0x55555555, b = 0x55555555;
        HRESULT hr = CALL5(event, 8, &code, &a, &b, 0);
        if (hr < 0) { return; }
        t(MAIN, "event"); f(MAIN, "code", (DWORD)code); f(MAIN, "a", code == EC_WINDOW_DESTROYED ? a != 0 : (DWORD)a); f(MAIN, "b", b != 0); end(MAIN);
        if (code == EC_COMPLETE) { finished = TRUE; }
        hr = CALL4(event, 12, code, a, b);
        if (hr != S_OK) { res(" FreeEventParams", hr); }
    }
}
static LRESULT CALLBACK graph_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_GRAPH) {
        notices++;
        if (wp != 0 || lp != 0x77) { t(MAIN, "notice"); f(MAIN, "wp", wp); f(MAIN, "lp", (DWORD)lp); end(MAIN); }
        drain();
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}
static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) { DispatchMessageA(&msg); }
    Sleep(5);
}
/* 終わりの知らせまで (長くても 20 秒) 待つ。 */
static inline void until_finished(void) {
    DWORD from = GetTickCount();
    while (!finished && GetTickCount() - from < 20000) { pump(); }
    if (!finished) { say("never finished"); }
}
/* 状態の切り替えが済むまで待つ。 */
static inline void settle(void) {
    DWORD state = 0x55555555, from = GetTickCount();
    HRESULT hr;
    do { hr = CALL3(control, 10, 1000, &state); pump(); } while (hr == VFW_S_INTERMEDIATE && GetTickCount() - from < 20000);
    t(MAIN, "GetState"); f(MAIN, "hr", (DWORD)hr); f(MAIN, "state", state); end(MAIN);
}
static inline void make_window(void) {
    WNDCLASSA wc = {0, graph_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeGraph"};
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeGraph", NULL, 0x80000000u, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
}
static void open_graph(void) {
    finished = FALSE;
    notices = 0;
    res("CoCreateInstance", CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &graph));
    res("IMediaControl", CALL3(graph, 0, &IID_CONTROL, &control));
    res("IMediaEventEx", CALL3(graph, 0, &IID_EVENTEX, &event));
    res("IMediaSeeking", CALL3(graph, 0, &IID_SEEKING, &seeking));
    res("IBasicAudio", CALL3(graph, 0, &IID_AUDIO, &audio));
}
static void close_graph(void) {
    f(MAIN, "notices", notices != 0); end(MAIN);
    f(MAIN, "audio", (DWORD)RELEASE(audio)); f(MAIN, "seeking", (DWORD)RELEASE(seeking)); f(MAIN, "event", (DWORD)RELEASE(event)); f(MAIN, "control", (DWORD)RELEASE(control)); end(MAIN);
    res("graph released", RELEASE(graph));
}
static inline void positions(const char *name) {
    TIME now = -1, stop = -1;
    HRESULT hr = CALL3(seeking, 15, &now, &stop);
    t(MAIN, name); f(MAIN, "hr", (DWORD)hr); f64(MAIN, "now", now); f64(MAIN, "stop", stop); end(MAIN);
}
#endif
