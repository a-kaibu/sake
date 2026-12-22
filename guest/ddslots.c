/*
 * 面の五つの版 (IDirectDrawSurface・2・3・4・7) の全ての方法と、IDirectDraw4・2 の方法を、同じ引数で一つずつ呼ぶ。
 *
 * 版で答えが違うのはどの方法かを確かめる。面はシステムメモリの R5G6B5 の 16×8 で、表示のドライバーに依らない。
 */
#include "ddpix.h"

typedef HRESULT(WINAPI *FAST)(void *self, DWORD x, DWORD y, void *source, DWORD *from, DWORD flags);
typedef HRESULT(WINAPI *OVERLAY)(void *self, void *from, void *onto, void *to, DWORD flags, void *fx);
typedef DWORD(WINAPI *SEEN)(void *surface, void *described, void *context);
typedef HRESULT(WINAPI *ENUM_ATTACHED)(void *self, void *context, SEEN call);
typedef HRESULT(WINAPI *KEEP)(void *self, const GUID *tag, const void *data, DWORD size, DWORD flags);
typedef HRESULT(WINAPI *TAKE)(void *self, const GUID *tag, void *data, DWORD *size);
typedef HRESULT(WINAPI *CLIPPER_MAKER)(void *self, DWORD flags, void **clipper, void *outer);
typedef HRESULT(WINAPI *PALETTE_MAKER)(void *self, DWORD flags, void *entries, void **palette, void *outer);
typedef HRESULT(WINAPI *IDENTIFY)(void *self, BYTE *identifier, DWORD flags);

static const struct form RGB565 = IS_RGB565;
static const struct form PAL8 = IS_PAL8;
static const char *version;
static DWORD listed;

/* 「版.方法」と答え。 */
static void row(const char *method, HRESULT hr) {
    put("\r\n");
    put(version);
    put(".");
    put(method);
    word("hr", (DWORD)hr);
}

static DWORD WINAPI list(void *surface, void *described, void *context) {
    (void)described;
    (void)context;
    listed++;
    release(surface);
    return 1;
}

static void paint(void *surface, DWORD seed) {
    BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16; x++) {
            store(pixels + y * got[4] + x * 2, 2, (y * 16 + x) % 7 * 0x111 + seed);
        }
    }
    close_pixels(surface);
}

/* 転送先の全ての画素の和。 */
static void total(void *surface) {
    BYTE *pixels = open_pixels(surface);
    DWORD sum = 0x811c9dc5u;
    DWORD x;
    DWORD y;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16; x++) {
            sum = (sum ^ load(pixels + y * got[4] + x * 2, 2)) * 0x01000193u;
        }
    }
    close_pixels(surface);
    word("sum", sum);
}

/* 転送・塗り・キー。`to` と `from` は同じ版。 */
static void moves(void *to, void *from) {
    DWORD part[4] = {2, 1, 10, 6};
    DWORD fx[25];
    DWORD key[2] = {0x222, 0x222};
    DWORD i;
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[20] = 0xf81f;
    paint(from, 0);
    paint(to, 0x4000);
    row("Blt", ((BLT)SLOT(to, 5))(to, NULL, from, NULL, BLT_WAIT, NULL));
    total(to);
    word("grow", (DWORD)((BLT)SLOT(to, 5))(to, NULL, from, part, BLT_WAIT, NULL));
    total(to);
    word("fill", (DWORD)((BLT)SLOT(to, 5))(to, part, NULL, NULL, BLT_WAIT | 0x400, fx));
    total(to);
    word("alone", (DWORD)((BLT)SLOT(to, 5))(to, NULL, NULL, NULL, BLT_WAIT, NULL));
    row("GetColorKey", ((CALL3)SLOT(from, 16))(from, (void *)8, key));
    key[0] = key[1] = 0x222;
    row("SetColorKey", ((CALL3)SLOT(from, 29))(from, (void *)8, key));
    key[0] = key[1] = 0;
    word("get", (DWORD)((CALL3)SLOT(from, 16))(from, (void *)8, key));
    word("low", key[0]);
    word("high", key[1]);
    row("BltFast", ((FAST)SLOT(to, 7))(to, 0, 0, from, NULL, 0x11));
    total(to);
    word("part", (DWORD)((FAST)SLOT(to, 7))(to, 4, 2, from, part, 0x10));
    total(to);
    word("past", (DWORD)((FAST)SLOT(to, 7))(to, 12, 2, from, part, 0x10));
    word("unkey", (DWORD)((CALL3)SLOT(from, 29))(from, (void *)8, NULL));
    row("BltBatch", ((CALL4)SLOT(to, 6))(to, NULL, NULL, NULL));
    row("GetBltStatus", ((CALL2)SLOT(to, 13))(to, NULL));
    word("can", (DWORD)((CALL2)SLOT(to, 13))(to, (void *)1));
    word("done", (DWORD)((CALL2)SLOT(to, 13))(to, (void *)2));
    row("GetFlipStatus", ((CALL2)SLOT(to, 18))(to, NULL));
    word("can", (DWORD)((CALL2)SLOT(to, 18))(to, (void *)1));
    word("done", (DWORD)((CALL2)SLOT(to, 18))(to, (void *)2));
    row("Flip", ((CALL3)SLOT(to, 11))(to, NULL, (void *)1));
}

/* 記述・Lock・DC。 */
static void views(void *surface) {
    static const DWORD SIZES[] = {0x6c, 0x7c};
    DWORD format[8] = {32, 0, 0, 0, 0, 0, 0, 0};
    DWORD caps[4] = {0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a};
    HANDLE dc = NULL;
    HANDLE again = NULL;
    HRESULT hr;
    DWORD i;
    row("GetCaps", ((CALL2)SLOT(surface, 14))(surface, caps));
    for (i = 0; i < 4; i++) {
        word("caps", caps[i]);
    }
    row("GetPixelFormat", ((CALL2)SLOT(surface, 21))(surface, format));
    for (i = 1; i < 8; i++) {
        word("format", format[i]);
    }
    row("GetSurfaceDesc", 0);
    for (i = 0; i < 2; i++) {
        clear(SIZES[i]);
        word("sized", (DWORD)((CALL2)SLOT(surface, 22))(surface, desc));
        word("flags", desc[1]);
        word("height", desc[2]);
        word("width", desc[3]);
        word("caps", desc[26]);
    }
    row("Lock", 0);
    for (i = 0; i < 2; i++) {
        clear(SIZES[i]);
        hr = ((LOCK)SLOT(surface, 25))(surface, NULL, desc, 1, NULL);
        word("sized", (DWORD)hr);
        word("flags", desc[1]);
        word("pixels", desc[9] != 0);
        if (hr == 0) {
            word("twice", (DWORD)((LOCK)SLOT(surface, 25))(surface, NULL, desc, 1, NULL));
            word("unlock", (DWORD)((CALL2)SLOT(surface, 32))(surface, NULL));
        }
    }
    row("Unlock", ((CALL2)SLOT(surface, 32))(surface, NULL));
    row("ReleaseDC", ((CALL2)SLOT(surface, 26))(surface, NULL));
    row("GetDC", ((CALL2)SLOT(surface, 17))(surface, &dc));
    word("some", dc != NULL);
    word("twice", (DWORD)((CALL2)SLOT(surface, 17))(surface, &again));
    clear(0x6c);
    word("lock", (DWORD)((LOCK)SLOT(surface, 25))(surface, NULL, desc, 1, NULL));
    word("release", (DWORD)((CALL2)SLOT(surface, 26))(surface, dc));
    row("IsLost", ((CALL1)SLOT(surface, 24))(surface));
    row("Restore", ((CALL1)SLOT(surface, 27))(surface));
    row("Initialize", ((CALL3)SLOT(surface, 23))(surface, NULL, NULL));
}

/* クリッパ・色表・付ける面・参照の数。 */
static void parts(void *surface, void *paletted, void *other) {
    static BYTE entries[1024];
    DWORD caps[4] = {ZBUFFER, 0, 0, 0};
    void *clipper = NULL;
    void *palette = NULL;
    void *found = NULL;
    HRESULT hr;
    ((CLIPPER_MAKER)SLOT(dd[0], 4))(dd[0], 0, &clipper, NULL);
    ((PALETTE_MAKER)SLOT(dd[0], 5))(dd[0], 0x44, entries, &palette, NULL);
    row("GetClipper", ((CALL2)SLOT(surface, 15))(surface, &found));
    word("some", found != NULL);
    row("SetClipper", ((CALL2)SLOT(surface, 28))(surface, clipper));
    word("refs", refs(clipper));
    hr = ((CALL2)SLOT(surface, 15))(surface, &found);
    word("get", (DWORD)hr);
    word("same", found == clipper);
    word("refs", refs(clipper));
    if (hr == 0) {
        release(found);
    }
    word("none", (DWORD)((CALL2)SLOT(surface, 28))(surface, NULL));
    word("refs", refs(clipper));
    found = NULL;
    row("GetPalette", ((CALL2)SLOT(paletted, 20))(paletted, &found));
    word("some", found != NULL);
    word("rgb", (DWORD)((CALL2)SLOT(surface, 20))(surface, &found));
    row("SetPalette", ((CALL2)SLOT(paletted, 31))(paletted, palette));
    word("refs", refs(palette));
    hr = ((CALL2)SLOT(paletted, 20))(paletted, &found);
    word("get", (DWORD)hr);
    word("same", found == palette);
    if (hr == 0) {
        release(found);
    }
    word("rgb", (DWORD)((CALL2)SLOT(surface, 31))(surface, palette));
    word("none", (DWORD)((CALL2)SLOT(paletted, 31))(paletted, NULL));
    word("again", (DWORD)((CALL2)SLOT(paletted, 31))(paletted, NULL));
    word("refs", refs(palette));
    row("AddAttachedSurface", ((CALL2)SLOT(surface, 3))(surface, NULL));
    word("plain", (DWORD)((CALL2)SLOT(surface, 3))(surface, other));
    found = NULL;
    row("GetAttachedSurface", ((CALL3)SLOT(surface, 12))(surface, caps, &found));
    word("some", found != NULL);
    listed = 0;
    row("EnumAttachedSurfaces", ((ENUM_ATTACHED)SLOT(surface, 9))(surface, NULL, list));
    word("listed", listed);
    row("DeleteAttachedSurface", ((CALL3)SLOT(surface, 8))(surface, NULL, NULL));
    word("other", (DWORD)((CALL3)SLOT(surface, 8))(surface, NULL, other));
    word("flag", (DWORD)((CALL3)SLOT(surface, 8))(surface, (void *)1, NULL));
    release(clipper);
    release(palette);
    row("AddRef", ((CALL1)SLOT(surface, 1))(surface));
    row("Release", ((CALL1)SLOT(surface, 2))(surface));
    found = NULL;
    hr = ((CALL3)SLOT(surface, 0))(surface, &FACES[9].iid, &found);
    row("QueryInterface", hr);
    word("some", found != NULL);
}

/* オーバレイでない面の、オーバレイの方法。 */
static void overlays(void *surface) {
    DWORD x = 0x5a5a5a5a;
    DWORD y = 0x5a5a5a5a;
    row("AddOverlayDirtyRect", ((CALL2)SLOT(surface, 4))(surface, NULL));
    listed = 0;
    row("EnumOverlayZOrders", ((CALL4)SLOT(surface, 10))(surface, NULL, NULL, (void *)list));
    word("listed", listed);
    word("null", (DWORD)((CALL4)SLOT(surface, 10))(surface, NULL, NULL, NULL));
    row("GetOverlayPosition", ((CALL3)SLOT(surface, 19))(surface, &x, &y));
    word("x", x);
    word("y", y);
    row("SetOverlayPosition", ((CALL3)SLOT(surface, 30))(surface, NULL, NULL));
    row("UpdateOverlay", ((OVERLAY)SLOT(surface, 33))(surface, NULL, NULL, NULL, 0, NULL));
    row("UpdateOverlayDisplay", ((CALL2)SLOT(surface, 34))(surface, NULL));
    word("flag", (DWORD)((CALL2)SLOT(surface, 34))(surface, (void *)1));
    row("UpdateOverlayZOrder", ((CALL3)SLOT(surface, 35))(surface, NULL, NULL));
}

/* 2 から足された方法 (36 から 38)、3 から (39)、4 から (40 から 44)。 */
static void later(void *surface, DWORD face) {
    static const GUID TAG = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};
    static const BYTE DATA[] = {1, 2, 3, 4, 5, 6, 7, 8};
    BYTE back[16];
    void *owner = NULL;
    DWORD size = 16;
    DWORD i;
    if (face < 2) {
        return;
    }
    row("GetDDInterface", ((CALL2)SLOT(surface, 36))(surface, &owner));
    word("same", owner == dd[0]);
    if (owner != NULL) {
        release(owner);
    }
    row("PageLock", ((CALL2)SLOT(surface, 37))(surface, NULL));
    word("flag", (DWORD)((CALL2)SLOT(surface, 37))(surface, (void *)1));
    row("PageUnlock", ((CALL2)SLOT(surface, 38))(surface, NULL));
    word("flag", (DWORD)((CALL2)SLOT(surface, 38))(surface, (void *)1));
    if (face < 3) {
        return;
    }
    row("SetSurfaceDesc", ((CALL3)SLOT(surface, 39))(surface, NULL, NULL));
    if (face < 4) {
        return;
    }
    for (i = 0; i < 16; i++) {
        back[i] = 0x5a;
    }
    row("FreePrivateData", ((CALL2)SLOT(surface, 42))(surface, (void *)&TAG));
    row("GetPrivateData", ((TAKE)SLOT(surface, 41))(surface, &TAG, back, &size));
    word("size", size);
    row("SetPrivateData", ((KEEP)SLOT(surface, 40))(surface, &TAG, DATA, 8, 0));
    size = 16;
    word("get", (DWORD)((TAKE)SLOT(surface, 41))(surface, &TAG, back, &size));
    word("size", size);
    word("first", back[0]);
    word("last", back[7]);
    word("past", back[8]);
    size = 4;
    back[0] = 0x5a;
    word("short", (DWORD)((TAKE)SLOT(surface, 41))(surface, &TAG, back, &size));
    word("size", size);
    word("first", back[0]);
    size = 0;
    word("ask", (DWORD)((TAKE)SLOT(surface, 41))(surface, &TAG, NULL, &size));
    word("size", size);
    word("free", (DWORD)((CALL2)SLOT(surface, 42))(surface, (void *)&TAG));
    word("again", (DWORD)((CALL2)SLOT(surface, 42))(surface, (void *)&TAG));
    size = 0;
    row("GetUniquenessValue", ((CALL2)SLOT(surface, 43))(surface, &size));
    word("value", size);
    row("ChangeUniquenessValue", ((CALL1)SLOT(surface, 44))(surface));
    word("get", (DWORD)((CALL2)SLOT(surface, 43))(surface, &size));
    word("value", size);
}

/* IDirectDraw4 と 2 の、面を作らない方法。 */
static void draws(DWORD root) {
    static BYTE identifier[0x430];
    DWORD caps[4] = {VIDEO, 0, 0, 0};
    DWORD all = 0;
    DWORD left = 0;
    void *found = (void *)0x5a5a5a5a;
    version = ROOTS[root].name;
    row("GetAvailableVidMem", ((CALL4)SLOT(dd[root], 23))(dd[root], caps, (void **)&all, &left));
    word("some", all != 0);
    word("within", left <= all);
    if (root > 1) {
        return;
    }
    row("GetSurfaceFromDC", ((CALL3)SLOT(dd[root], 24))(dd[root], NULL, &found));
    word("out", (DWORD)found);
    row("RestoreAllSurfaces", ((CALL1)SLOT(dd[root], 25))(dd[root]));
    row("TestCooperativeLevel", ((CALL1)SLOT(dd[root], 26))(dd[root]));
    row("GetDeviceIdentifier", ((IDENTIFY)SLOT(dd[root], 27))(dd[root], identifier, 0));
    word("named", identifier[0] != 0);
    word("null", (DWORD)((IDENTIFY)SLOT(dd[root], 27))(dd[root], NULL, 0));
}

void entry(void) {
    DWORD face;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddslots: start");
    open_all(EX);
    for (face = 1; face < ALL_FACES; face++) {
        const struct form *const FORMS[] = {&RGB565, &RGB565, &PAL8};
        void *surfaces[3];
        DWORD i;
        for (i = 0; i < 3; i++) {
            void *whole = made(FORMS[i], PLAIN | SYSTEM, 16, 8);
            ask(whole, face, &surfaces[i]);
            release(whole);
        }
        version = FACES[face].name;
        moves(surfaces[0], surfaces[1]);
        views(surfaces[0]);
        parts(surfaces[0], surfaces[2], surfaces[1]);
        overlays(surfaces[0]);
        later(surfaces[0], face);
        for (i = 0; i < 3; i++) {
            word("end", release(surfaces[i]));
        }
    }
    draws(0);
    draws(1);
    draws(2);
    put("\r\n");
    end_all();
    put("ddslots: exit\r\n");
    ExitProcess(42);
}
