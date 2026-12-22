/*
 * メモリの場所を名指した DirectDraw の面。体験版 9ecfad46086a (吉里吉里2) は IDirectDraw2 で DDSCAPS_OFFSCREENPLAIN・
 * DDSCAPS_VIDEOMEMORY・DDSCAPS_LOCALVIDMEM の面を作って、描く速さを測る。
 *
 * 性質の組ごとに CreateSurface の答え、書かれた番地が NULL か、GetSurfaceDesc の旗・大きさ・形式・性質、画素の書き込みが
 * 写しても残るかを書く。横の幅 (pitch) は表示の装置で違うので、幅の 4 倍以上かだけを書く。協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_V7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_V2 = {0xb3a6f3e0u, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

/* 仮想関数の表の番号で呼ぶ (IDirectDraw2 と DDSURFACEDESC の宣言は ddraw.h に無い)。 */
typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *CALL2)(void *self, void *a);
typedef HRESULT(WINAPI *CALL3)(void *self, const void *a, void *b);
typedef HRESULT(WINAPI *CALL4)(void *self, void *a, void **b, void *c);
typedef HRESULT(WINAPI *CALL5)(void *self, void *a, void *b, DWORD c, void *d);
typedef HRESULT(WINAPI *LEVEL)(void *self, HWND hwnd, DWORD flags);
#define SLOT(object, at) ((*(void ***)(object))[at])

static DWORD desc[31];

/* DDSURFACEDESC2 (0x7c) と DDSURFACEDESC (0x6c) は、ここで使う欄の位置が同じ。 */
static void prepare(DWORD size, DWORD caps, DWORD width, DWORD height) {
    DWORD i;
    for (i = 0; i < sizeof desc / sizeof desc[0]; i++) {
        desc[i] = 0;
    }
    desc[0] = size;
    if (width != 0) {
        desc[1] = 7;
        desc[2] = height;
        desc[3] = width;
        desc[26] = caps;
    }
}

static void surface(const char *name, void *dd, DWORD size, DWORD caps) {
    void *made = (void *)0x5a5a5a5a;
    DWORD i;
    prepare(size, caps, 40, 24);
    line(name, (DWORD)((CALL4)SLOT(dd, 6))(dd, desc, &made, NULL));
    if (made == NULL || made == (void *)0x5a5a5a5a) {
        line("  out", (DWORD)made);
        return;
    }
    prepare(size, 0, 0, 0);
    line("  desc", (DWORD)((CALL2)SLOT(made, 22))(made, desc));
    line("  flags", desc[1]);
    line("  height", desc[2]);
    line("  width", desc[3]);
    line("  pitch.enough", desc[4] >= 160);
    for (i = 18; i < 26; i++) {
        line("  format", desc[i]);
    }
    line("  caps", desc[26]);
    prepare(size, 0, 0, 0);
    line("  lock", (DWORD)((CALL5)SLOT(made, 25))(made, NULL, desc, 1, NULL));
    if (desc[9] != 0) {
        DWORD *row = (DWORD *)(desc[9] + desc[4] * 23);
        row[39] = 0x00123456;
        line("  unlock", (DWORD)((CALL2)SLOT(made, 32))(made, NULL));
        prepare(size, 0, 0, 0);
        line("  relock", (DWORD)((CALL5)SLOT(made, 25))(made, NULL, desc, 1, NULL));
        if (desc[9] != 0) {
            row = (DWORD *)(desc[9] + desc[4] * 23);
            line("  kept", row[39] & 0xffffffu);
            ((CALL2)SLOT(made, 32))(made, NULL);
        }
    }
    line("  release", (DWORD)((CALL1)SLOT(made, 2))(made));
}

static void every(const char *title, void *dd, DWORD size) {
    line(title, size);
    surface("plain", dd, size, 0x40);
    surface("video", dd, size, 0x4040);
    surface("local", dd, size, 0x10004040);
    surface("local.alone", dd, size, 0x10000040);
    surface("nonlocal", dd, size, 0x20004040);
    surface("both", dd, size, 0x30004040);
    surface("system", dd, size, 0x840);
    surface("system.video", dd, size, 0x4840);
    surface("untyped", dd, size, 0x4000);
}

void entry(void) {
    void *second = NULL;
    void *seventh = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddvidmem: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, &seventh, &IID_V7, NULL));
    line("level", (DWORD)((LEVEL)SLOT(seventh, 20))(seventh, NULL, 8));
    every("seventh", seventh, 0x7c);
    line("query", (DWORD)((CALL3)SLOT(seventh, 0))(seventh, &IID_V2, &second));
    line("level.second", (DWORD)((LEVEL)SLOT(second, 20))(second, NULL, 8));
    every("second", second, 0x6c);
    put("ddvidmem: exit\r\n");
    ExitProcess(42);
}
