/*
 * 見えるウィザードの「インストール中」のページの、進み具合の棒 (msctls_progress32 を元にしたクラス) が、動かすタイマー (番号 2) と伸びの途中の
 * PBM_SETPOS で、その場で描き直すか、描き直しを求めるだけかを確かめるシナリオ。体験版 c02c の Inno Setup は、ファイルを写す間に位置を何度も
 * 進める。
 *
 * タイマーを一つずつ渡し、最後のエラーと、描き直しが残ったかを書く。時刻で変わる途中の位置は、伸びる式に合うかだけを書く。棒の部品は
 * guest/wizmeter.h、資源は guest/wizbeat.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizbeat"
#include "wizmeter.h"

IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

#define PBM_SETRANGE32 0x0406u
/* GetTickCount の刻み (ms)。 */
#define TICK 16u

/* 伸び始めた時刻。 */
static DWORD begun;

/* 時計が `from` から `ms` 進むまで待つ。 */
static void until(DWORD from, DWORD ms) {
    while (GetTickCount() - from < ms) {
        Sleep(1);
    }
}

/* タイマー 2 を渡し、最後のエラーと、描き直しが残ったかを書く。 */
static void beat(void) {
    DWORD error;
    SetLastError(1234u);
    derived_proc(bar, WM_TIMER, 2, 0);
    error = GetLastError();
    put(error == 0 ? " now" : error == 1234u ? " kept" : " other");
    put(dirty() ? "+dirty" : "+clean");
}

/* 位置を `position` にして、答えと最後のエラーと、描き直しが残ったかを書く。 */
static void set(DWORD position) {
    DWORD error;
    LRESULT old;
    SetLastError(1234u);
    old = SendMessageA(bar, PBM_SETPOS, position, 0);
    error = GetLastError();
    put(" set=");
    put_count((int)position);
    put(" old=");
    put_count((int)old);
    put(error == 0 ? " now" : error == 1234u ? " kept" : " other");
    put(dirty() ? "+dirty" : "+clean");
}

static void paint(void) {
    UpdateWindow(bar);
}

static void shown(void) {
    paint();
    capture();
    put(" filled=");
    put_count(filled());
}

/* 光を消して 100 まで伸ばし終える。`lit` なら光を始める。届いたものを先に配って、応答の無いウィンドウにされないようにする。 */
static void ready(const char *name, BOOL lit) {
    MSG msg;
    int i;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SendMessageA(bar, PBM_SETPOS, 0, 0);
    for (i = 0; i < 60; i++) {
        step(2);
    }
    SendMessageA(bar, PBM_SETPOS, 100, 0);
    Sleep(620);
    step(2);
    step(2);
    if (lit) {
        step(3);
        step(2);
    }
    put(lit ? "lit " : "dark ");
    put(name);
}

/* 300 へ伸ばし始める。 */
static void start(void) {
    set(300);
    begun = GetTickCount();
    paint();
}

/* 100 から 300 へ伸びている途中の、始めから 200 ms までを、描きながら進める。 */
static void halfway(void) {
    start();
    until(begun, 100);
    step(2);
    until(begun, 200);
    step(2);
}

/* 写した棒の幅が、`from` から 450 へ伸び始めて `ms` の後のものか。 */
static BOOL grown_from(int from, int ms) {
    int width = from + (450 - from) * ms / SPAN;
    return filled() >= width - 2 && filled() <= width + 2;
}

static void scenes(BOOL lit) {
    DWORD before;
    DWORD after;
    DWORD least;
    DWORD most;
    DWORD ms;
    BOOL shown_fits = FALSE;
    BOOL clock_fits = FALSE;
    int from;

    /* 描いてすぐと、間を空けて。 */
    ready("gap", lit);
    start();
    until(begun, 60);
    beat();
    paint();
    until(begun, 120);
    beat();
    paint();
    until(begun, 370);
    beat();
    paint();
    put("\r\n");

    /* タイマーは続くが描いていない。 */
    ready("unpainted", lit);
    start();
    until(begun, 60);
    beat();
    paint();
    before = GetTickCount();
    until(before, 60);
    beat();
    until(before, 100);
    beat();
    until(before, 250);
    beat();
    until(before, 310);
    beat();
    paint();
    put("\r\n");

    /* タイマーは無いが描いている。 */
    ready("painted", lit);
    start();
    until(begun, 60);
    beat();
    paint();
    until(begun, 160);
    InvalidateRect(bar, NULL, FALSE);
    paint();
    until(begun, 250);
    beat();
    paint();
    put("\r\n");

    /* 伸び終わり: 間を空けないとき。 */
    ready("end", lit);
    start();
    for (ms = 90; ms <= 450; ms += 90) {
        until(begun, ms);
        step(2);
    }
    until(begun, 550);
    beat();
    shown();
    beat();
    paint();
    until(begun, 900);
    beat();
    shown();
    put("\r\n");

    /* 伸び終わり: 間を空けたとき。 */
    ready("late", lit);
    start();
    until(begun, 700);
    beat();
    shown();
    beat();
    shown();
    put("\r\n");

    /* 位置を替えてから 1 秒の後に、もう一度替える。 */
    ready("idle", lit);
    Sleep(1000);
    start();
    until(begun, 60);
    beat();
    paint();
    put("\r\n");

    /* 伸びの途中で、描かずに 120 ms 置いてから、もっと上へ。500 ms かけて伸びるのが、前に描いた位置からか、替えた時刻の位置からか。 */
    ready("up", lit);
    halfway();
    capture();
    from = filled();
    until(begun, 320);
    before = GetTickCount();
    set(450);
    after = GetTickCount();
    paint();
    until(after, 100);
    beat();
    paint();
    until(after, 200);
    least = GetTickCount() - after;
    step(2);
    most = GetTickCount() - before;
    capture();
    /* GetTickCount は約 16 ms ごとに進むので、測った時間の前後をその分広げる。二つの式の幅は 25 画素を超えて違う。 */
    for (ms = least - TICK; ms <= most + TICK; ms++) {
        DWORD at;
        shown_fits = shown_fits || grown_from(from, (int)ms);
        for (at = before - begun - TICK; at <= after - begun + TICK; at++) {
            clock_fits = clock_fits || grown_from(100 + 200 * (int)at / SPAN, (int)ms);
        }
    }
    put_value(" from shown", shown_fits);
    put_value(" from clock", clock_fits);
    until(after, 700);
    beat();
    shown();
    put("\r\n");

    /* 伸びの途中で、見せている位置より上の、前の位置より下へ。 */
    ready("between", lit);
    halfway();
    set(280);
    shown();
    until(begun, 260);
    beat();
    paint();
    until(begun, 900);
    beat();
    shown();
    put("\r\n");

    /* 伸びの途中で、見せている位置より下へ。 */
    ready("below", lit);
    halfway();
    set(50);
    shown();
    until(begun, 260);
    beat();
    paint();
    until(begun, 900);
    beat();
    shown();
    put("\r\n");

    /* 伸びの途中で、同じ位置へ。 */
    ready("same", lit);
    halfway();
    set(300);
    paint();
    until(begun, 260);
    beat();
    paint();
    until(begun, 900);
    beat();
    shown();
    put("\r\n");
}

void entry(void) {
    BITMAPINFO1 info = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    HWND inner;
    HWND page;
    (void)&focus;
    (void)&picture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    activate_varies = 1;
    form = open_wizard(&inner);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    inherit("msctls_progress32", "SakeBar", bar_proc, 5, 5);
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 47, 66, WIDE, 219, inner);
    bar = window("bar", 5, "SakeBar", 0, 0x44000001u, "", 0, 39, WIDE, TALL, page);
    held = 1;
    SendMessageA(bar, PBM_SETRANGE32, 0, WIDE);
    reveal(bar);
    reveal(page);

    /* 見せた後の、まだ一度も描いていない棒。 */
    put("fresh");
    set(100);
    beat();
    beat();
    put("\r\n");
    deliver();

    scenes(FALSE);
    scenes(TRUE);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
