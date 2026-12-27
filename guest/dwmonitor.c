/*
 * IDWriteFactory の描画の設定を作る方法 (小数の引数を取る CreateCustomRenderingParams の四つを含む) と、作った描画の設定の値
 * (小数の答えを含む)。
 * 32 ビットと x64 の両方から呼ぶので、ポインタはポインタの型で渡す。
 *
 * CreateRenderingParams の値は機械の設定 (ClearType の調整) なので、guest/dwparams.c と同じ並びで書く。
 */
#include "answer.h"

typedef DWORD(WINAPI *GETFN)(void *self);
typedef float(WINAPI *GETFLOATFN)(void *self);
typedef DWORD(WINAPI *OUTFN)(void *self, void **got);
typedef DWORD(WINAPI *MONITORFN)(void *self, void *monitor, void **got);

typedef DWORD(WINAPI *CUSTOM0)(void *self, float gamma, float contrast, float level, DWORD geometry, DWORD mode, void **got);
typedef DWORD(WINAPI *CUSTOM1)(void *self, float gamma, float contrast, float gray, float level, DWORD geometry, DWORD mode, void **got);
typedef DWORD(WINAPI *CUSTOM2)(void *self, float gamma, float contrast, float gray, float level, DWORD geometry, DWORD mode, DWORD fit, void **got);

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const DWORD *iid, void **factory);
IMPORT void *WINAPI MonitorFromWindow(void *window, DWORD flags);

#define SLOT(object, at, type) ((type)(*(void ***)(object))[at])
#define UNTOUCHED ((void *)0xCCCCCCCCu)

static const DWORD factory_iid[4] = {0xB859EE5Au, 0x4B5BD838u, 0xDC1AE8A2u, 0x48DB937Du};
static void *factory;
/* 小数を使うゲストの求める名前。 */
int _fltused = 0;

static DWORD float_bits(float value) {
    union {
        float value;
        DWORD bits;
    } u;
    u.value = value;
    return u.bits;
}

static void values(void *params) {
    line("  gamma", float_bits(SLOT(params, 3, GETFLOATFN)(params)));
    line("  contrast", float_bits(SLOT(params, 4, GETFLOATFN)(params)));
    line("  level", float_bits(SLOT(params, 5, GETFLOATFN)(params)));
    line("  geometry", SLOT(params, 6, GETFN)(params));
    line("  mode", SLOT(params, 7, GETFN)(params));
    line("  gray", float_bits(SLOT(params, 8, GETFLOATFN)(params)));
    line("  fit", SLOT(params, 9, GETFN)(params));
    line("  mode1", SLOT(params, 10, GETFN)(params));
}

static void show(const char *name, DWORD hr, void *got) {
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line("  hr", hr);
    line("  error", error);
    line("  null", got == NULL);
    line("  untouched", got == UNTOUCHED);
    if (hr == 0) {
        values(got);
        line("  add", SLOT(got, 1, GETFN)(got));
        line("  release", SLOT(got, 2, GETFN)(got));
        line("  release", SLOT(got, 2, GETFN)(got));
    }
}

static void monitor(const char *name, void *handle) {
    void *got = UNTOUCHED;
    DWORD hr;
    SetLastError(MARK);
    hr = SLOT(factory, 11, MONITORFN)(factory, handle, &got);
    show(name, hr, got);
}

/* 値を渡して作る四つの方法。引数ごとに違う値で、並びの取り違えを出力に出す。最後は受けないガンマ。 */
static void customs(void) {
    void *got = UNTOUCHED;
    DWORD hr;
    SetLastError(MARK);
    hr = SLOT(factory, 12, CUSTOM0)(factory, 1.5f, 0.25f, 0.75f, 2, 4, &got);
    show("custom", hr, got);
    got = UNTOUCHED;
    SetLastError(MARK);
    hr = SLOT(factory, 25, CUSTOM1)(factory, 1.5f, 0.25f, 0.125f, 0.75f, 2, 4, &got);
    show("custom1", hr, got);
    got = UNTOUCHED;
    SetLastError(MARK);
    hr = SLOT(factory, 29, CUSTOM2)(factory, 2.5f, 0.375f, 0.625f, 0.875f, 1, 5, 2, &got);
    show("custom2", hr, got);
    got = UNTOUCHED;
    SetLastError(MARK);
    hr = SLOT(factory, 32, CUSTOM2)(factory, 2.5f, 0.375f, 0.625f, 0.875f, 1, 7, 2, &got);
    show("custom3", hr, got);
    got = UNTOUCHED;
    SetLastError(MARK);
    hr = SLOT(factory, 12, CUSTOM0)(factory, -1.0f, 0.25f, 0.75f, 2, 4, &got);
    show("custom negative", hr, got);
}

void entry(void) {
    void *got = UNTOUCHED;
    DWORD hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("factory", DWriteCreateFactory(0, factory_iid, &factory));
    SetLastError(MARK);
    hr = SLOT(factory, 10, OUTFN)(factory, &got);
    show("default", hr, got);
    monitor("monitor primary", MonitorFromWindow(NULL, 1));
    monitor("monitor null", NULL);
    monitor("monitor other", (void *)0x12345678u);
    monitor("monitor other again", (void *)0x12345678u);
    customs();
    line("factory release", SLOT(factory, 2, GETFN)(factory));
    ExitProcess(42);
}
