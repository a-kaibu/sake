#include "wasapi.h"

IMPORT DWORD WINAPI GetTickCount(void);
/*
 * 共有モードの出力の縦断シナリオ (体験版 35b2 の FMOD): 区画の借り方と返し方の順、溜まったフレームの数、始める・止める・巻き戻す、
 * 時計どおりに減ること、クライアントを先に手放したときの寿命。鳴らすのは無音だけ。時刻は走らせるたびに揺れるので、減り方は
 * 関係だけを書く。
 */

static void *client, *render;
static DWORD whole;

static DWORD padding(void) {
    DWORD frames = 0x55555555u;
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &frames);
    return frames;
}

static unsigned char *borrow(const char *name, DWORD frames) {
    unsigned char *data = KEPT;
    SetLastError(1234u);
    answer(name, SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, frames, (void **)&data));
    pointer("data", data);
    return data;
}

static void hand(const char *name, DWORD frames, DWORD flags) {
    SetLastError(1234u);
    answer(name, SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, frames, flags));
    line("  padding", padding());
}

static void turn(const char *name, DWORD slot) {
    SetLastError(1234u);
    answer(name, SLOT(PLAIN, client, slot)(client));
}

static BOOL blank(const unsigned char *data, DWORD bytes) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        if (data[i] != 0) {
            return 0;
        }
    }
    return 1;
}

void entry(void) {
    FORMAT *mix = NULL;
    unsigned char *base, *data;
    DWORD i, now, last, step, began, took, odd = 0, rose = 0, size;
    void *service;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapirender: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix);
    size = mix->align;
    answer("prepare", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 1000000, 0, mix, NULL));
    SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &whole);
    line("size", whole);
    answer("service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render));

    hand("return.first", 10, 0);
    hand("return.nothing", 0, 0);
    hand("return.nothing.flag", 0, 4);
    hand("return.first.flag", 10, 4);
    borrow("borrow.none", 0);
    hand("return.none", 0, 0);
    data = borrow("borrow.beyond", whole + 1);
    answer("borrow.null", SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 1, NULL));
    base = borrow("borrow.whole", whole);
    line("  blank", usable(base) && blank(base, whole * size));
    line("  aligned", (DWORD)(__UINTPTR_TYPE__)base & 7u);
    data = borrow("borrow.twice", 1);
    data = borrow("borrow.twice.none", 0);
    turn("reset.borrowed", CLIENT_RESET);
    turn("reset.borrowed.again", CLIENT_RESET);
    hand("return.beyond", whole + 1, 0);
    hand("return.beyond.flag", whole + 1, 4);
    hand("return.flag", 100, 4);
    turn("reset.borrowed.later", CLIENT_RESET);
    hand("return.part", 100, 2);
    data = borrow("borrow.next", 480);
    line("  offset", (DWORD)(data - base));
    hand("return.cancel", 0, 0);
    borrow("borrow.cancel", 480);
    hand("return.cancel.flag", 0, 4);
    hand("return.cancel.again", 0, 0);
    data = borrow("borrow.same", 480);
    line("  offset", (DWORD)(data - base));
    hand("return.same", 480, 2);
    data = borrow("borrow.over", whole - 580 + 1);
    data = borrow("borrow.rest", whole - 580);
    line("  offset", (DWORD)(data - base));
    hand("return.rest", whole - 580, 2);
    borrow("borrow.full", 1);
    borrow("borrow.full.none", 0);
    turn("reset", CLIENT_RESET);
    line("  padding", padding());
    data = borrow("borrow.reset", 480);
    line("  offset", (DWORD)(data - base));
    hand("return.reset", 480, 2);
    turn("reset.again", CLIENT_RESET);

    turn("stop.first", CLIENT_STOP);
    turn("start", CLIENT_START);
    turn("start.again", CLIENT_START);
    turn("reset.running", CLIENT_RESET);
    borrow("borrow.running", 480);
    turn("reset.running.borrowed", CLIENT_RESET);
    SetLastError(1234u);
    answer("return.running", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 0, 0));
    turn("stop", CLIENT_STOP);
    turn("stop.again", CLIENT_STOP);
    turn("reset.stopped", CLIENT_RESET);
    data = borrow("borrow.fill", whole);
    line("  offset", (DWORD)(data - base));
    hand("return.fill", whole, 2);
    Sleep(50);
    line("still", padding() == whole);
    turn("start", CLIENT_START);
    /* 60 ミリ秒の間に、周期 (480 フレーム) の倍数だけ減る。 */
    last = whole;
    began = GetTickCount();
    for (i = 0; i < 60; i++) {
        Sleep(1);
        now = padding();
        rose += now > last;
        step = last - now;
        odd += step % 480u != 0;
        last = now;
    }
    line("rose", rose);
    line("odd", odd);
    line("fell", last < whole);
    /* Sleep(1) の長さはタイマーの刻みで 1ms から 16ms まで変わるので、残りがあるかは実行のたびに違う。書くのは、かかった
     * 時間に合うか: 100ms 分の緩衝は、80ms 以内なら残り、120ms を超えたら空になる。 */
    took = GetTickCount() - began;
    line("left.as-time-says", (took > 80 || last > 0) && (took <= 120 || last == 0));
    /* 使い切るまで待っても、止まらずに 0 のまま。 */
    Sleep(200);
    line("empty", padding());
    turn("start.empty", CLIENT_START);
    data = borrow("borrow.late", whole);
    hand("return.late", 0, 0);
    data = borrow("borrow.late", 960);
    line("  inside", (DWORD)(data - base) < whole * size);
    SetLastError(1234u);
    answer("return.late", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 960, 2));
    turn("stop", CLIENT_STOP);
    last = padding();
    Sleep(50);
    line("kept", padding() == last);
    turn("reset", CLIENT_RESET);
    line("padding", padding());
    data = borrow("borrow.last", 480);
    line("  offset", (DWORD)(data - base));
    hand("return.last", 480, 2);
    turn("start", CLIENT_START);
    /* 参照の数と寿命: 出力の面が、クライアントの後まで残る。 */
    answer("service.again", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &service));
    line("  same", service == render);
    answer("service.release", release(service));
    answer("client.release", release(client));
    data = borrow("borrow.orphan", 1);
    answer("return.orphan", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 0, 0));
    answer("render.release", release(render));
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapirender: end\r\n");
    ExitProcess(42);
}
