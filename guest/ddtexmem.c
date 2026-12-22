/*
 * メモリの場所を名指した DirectDraw のテクスチャと、種類の旗の無い面。体験版 9ecfad46086a (吉里吉里2) は
 * DDSCAPS_TEXTURE・DDSCAPS_VIDEOMEMORY・DDSCAPS_LOCALVIDMEM のテクスチャを作る。
 *
 * 性質の組と大きさ (2 のべき乗と、そうでないもの) ごとに、CreateSurface の答え、書かれた番地が NULL か、GetSurfaceDesc と
 * GetCaps の性質を書く。協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_V7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_V2 = {0xb3a6f3e0u, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *CALL2)(void *self, void *a);
typedef HRESULT(WINAPI *CALL3)(void *self, const void *a, void *b);
typedef HRESULT(WINAPI *CALL4)(void *self, void *a, void **b, void *c);
typedef HRESULT(WINAPI *LEVEL)(void *self, HWND hwnd, DWORD flags);
#define SLOT(object, at) ((*(void ***)(object))[at])

static DWORD desc[31];

static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof desc / sizeof desc[0]; i++) {
        desc[i] = 0;
    }
    desc[0] = sizeof desc;
}

/* GetCaps の答えと、書かれた四つの語 (書かれなかった語は 0x5a5a5a5a のまま)。 */
static void getcaps(void *made) {
    DWORD got[4];
    DWORD i;
    for (i = 0; i < 4; i++) {
        got[i] = 0x5a5a5a5a;
    }
    line("  getcaps", (DWORD)((CALL2)SLOT(made, 14))(made, got));
    for (i = 0; i < 4; i++) {
        line("  word", got[i]);
    }
}

/* IDirectDraw2 の面 (DDSCAPS は 4 バイト) の GetCaps。 */
static void second(void *dd, DWORD caps) {
    void *two = NULL;
    void *made = NULL;
    line("second", (DWORD)((CALL3)SLOT(dd, 0))(dd, &IID_V2, &two));
    line("  level", (DWORD)((LEVEL)SLOT(two, 20))(two, NULL, 8));
    clear();
    desc[0] = 0x6c;
    desc[1] = 7;
    desc[2] = 32;
    desc[3] = 64;
    desc[26] = caps;
    line("  hr", (DWORD)((CALL4)SLOT(two, 6))(two, desc, &made, NULL));
    if (made != NULL) {
        getcaps(made);
        line("  release", (DWORD)((CALL1)SLOT(made, 2))(made));
    }
}

static void surface(void *dd, DWORD caps, DWORD width, DWORD height) {
    void *made = (void *)0x5a5a5a5a;
    clear();
    desc[1] = 7;
    desc[2] = height;
    desc[3] = width;
    desc[26] = caps;
    put("caps=");
    put_hex(caps);
    put(" width=");
    put_hex(width);
    put(" height=");
    put_hex(height);
    line(" hr", (DWORD)((CALL4)SLOT(dd, 6))(dd, desc, &made, NULL));
    if (made == NULL || made == (void *)0x5a5a5a5a) {
        line("  out", (DWORD)made);
        return;
    }
    clear();
    line("  desc", (DWORD)((CALL2)SLOT(made, 22))(made, desc));
    line("  flags", desc[1]);
    line("  height", desc[2]);
    line("  width", desc[3]);
    line("  bits", desc[21]);
    line("  caps", desc[26]);
    line("  caps2", desc[27]);
    getcaps(made);
    line("  release", (DWORD)((CALL1)SLOT(made, 2))(made));
}

void entry(void) {
    static const DWORD places[] = {0, 0x4000, 0x10004000, 0x10000000, 0x20004000, 0x20000000, 0x30004000, 0x800, 0x4800};
    static const DWORD kinds[] = {0x1000, 0x1040, 0, 0x3000, 0x2000};
    void *dd = NULL;
    DWORD kind;
    DWORD place;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddtexmem: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_V7, NULL));
    line("level", (DWORD)((LEVEL)SLOT(dd, 20))(dd, NULL, 8));
    for (kind = 0; kind < sizeof kinds / sizeof kinds[0]; kind++) {
        for (place = 0; place < sizeof places / sizeof places[0]; place++) {
            surface(dd, kinds[kind] | places[place], 64, 32);
            surface(dd, kinds[kind] | places[place], 40, 24);
        }
    }
    second(dd, 0x40);
    second(dd, 0x1000);
    put("ddtexmem: exit\r\n");
    ExitProcess(42);
}
