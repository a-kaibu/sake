/*
 * IDWriteFactory::CreateRenderingParams・CreateMonitorRenderingParams と、作った描画の設定の値 (小数の答えを含む)。
 * 32 ビットと x64 の両方から呼ぶので、ポインタはポインタの型で渡す。
 *
 * CreateRenderingParams の値は機械の設定 (ClearType の調整) なので、guest/dwparams.c と同じ並びで書く。
 */
#include "answer.h"

typedef DWORD(WINAPI *GETFN)(void *self);
typedef float(WINAPI *GETFLOATFN)(void *self);
typedef DWORD(WINAPI *OUTFN)(void *self, void **got);
typedef DWORD(WINAPI *MONITORFN)(void *self, void *monitor, void **got);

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
    line("factory release", SLOT(factory, 2, GETFN)(factory));
    ExitProcess(42);
}
