/*
 * DuplicateSurface の写しに残る、元の面に付けた物 (キー・一意さの数・データ・色表・クリッパ・下の段・裏の面) と、写しの解放。
 */
#include "ddpix.h"

typedef HRESULT(WINAPI *DATA)(void *self, const GUID *tag, const void *data, DWORD size, DWORD flags);
typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const DWORD *entries, void **made, void *outer);

static const struct form RGB32 = IS_RGB32;

/* 元の面に決めた物のうち、写しにもあるもの。`what` は 0 ならキー・一意さの数・データ、1 なら色表、2 ならクリッパ、3 ならミップマップの下の段、4 なら裏の面。 */
static void kept(DWORD caps, DWORD what) {
    static const GUID TAG = {0x5a4b3c2du, 0x1111, 0x2222, {1, 2, 3, 4, 5, 6, 7, 8}};
    static DWORD entries[256];
    struct wanted wanted = {HAS_CAPS | HAS_SIZE, 8, 8, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD below[4] = {MIPMAP, 0, 0, 0};
    DWORD key[2] = {7, 7};
    DWORD data = 0x12345678u;
    DWORD length = 4;
    void *source = NULL;
    void *copy = NULL;
    void *thing = NULL;
    void *found = NULL;
    if (what == 1) {
        wanted.flags |= HAS_FORMAT;
        wanted.format[0] = 0x60;
        wanted.format[2] = 8;
    } else if (what == 3) {
        wanted.flags |= HAS_LEVELS;
        wanted.count = 2;
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | (caps & (SYSTEM | VIDEO));
    } else if (what == 4) {
        wanted.caps[0] = PLAIN | FLIP | COMPLEX | (caps & (SYSTEM | VIDEO));
        below[0] = 4;
    }
    word("kept", what);
    word("caps", wanted.caps[0]);
    if (what == 4) {
        clear(0x7c);
        desc[1] = HAS_CAPS | HAS_SIZE | HAS_BACKS;
        desc[2] = 8;
        desc[3] = 8;
        desc[5] = 1;
        desc[26] = wanted.caps[0];
        word("made", (DWORD)((CALL4)SLOT(dd[0], 6))(dd[0], desc, &source, NULL));
    } else {
        word("made", (DWORD)make(0, &wanted, &source));
    }
    if (what == 0) {
        word("setkey", (DWORD)((CALL3)SLOT(source, 29))(source, (void *)8, key));
        word("change", (DWORD)((CALL1)SLOT(source, 44))(source));
        word("data", (DWORD)((DATA)SLOT(source, 40))(source, &TAG, &data, 4, 0));
    } else if (what == 1) {
        word("palette", (DWORD)((MAKE_PALETTE)SLOT(dd[0], 5))(dd[0], 0x44, entries, &thing, NULL));
        word("set", (DWORD)((CALL2)SLOT(source, 31))(source, thing));
        word("refs", refs(thing));
    } else if (what == 2) {
        word("clipper", (DWORD)((CALL4)SLOT(dd[0], 4))(dd[0], NULL, &thing, NULL));
        word("set", (DWORD)((CALL2)SLOT(source, 28))(source, thing));
        word("refs", refs(thing));
    }
    word("copy", (DWORD)((CALL3)SLOT(dd[0], 7))(dd[0], source, &copy));
    if (what == 0) {
        key[0] = key[1] = 0;
        word("key", (DWORD)((CALL3)SLOT(copy, 16))(copy, (void *)8, key));
        word("low", key[0]);
        data = 0;
        word("unique", (DWORD)((CALL2)SLOT(copy, 43))(copy, &data));
        word("value", data);
        data = 0;
        word("data", (DWORD)((CALL4)SLOT(copy, 41))(copy, (void *)&TAG, (void **)&data, &length));
        word("value", data);
    } else if (what < 3) {
        word("refs", refs(thing));
        word("get", (DWORD)((CALL2)SLOT(copy, what == 1 ? 20 : 15))(copy, &found));
        word("same", found == thing);
        word("refs", refs(thing));
    } else {
        word("below", (DWORD)((CALL3)SLOT(copy, 12))(copy, below, &found));
        word("found", found != NULL);
    }
    clear(0x7c);
    word("desc", (DWORD)((CALL2)SLOT(copy, 22))(copy, desc));
    word("flags", desc[1]);
    word("caps", desc[26]);
    word("levels", desc[6]);
    word("low", desc[16]);
    word("release", release(copy));
    if (thing != NULL) {
        word("refs", refs(thing));
    }
    put("\r\n");
}

/* 写しを解放した後の元の面。 */
static void dropped(DWORD caps) {
    void *source = made(&RGB32, caps, 8, 8);
    void *copy = NULL;
    store(open_pixels(source), 4, 0x11223344u);
    close_pixels(source);
    word("dropped", caps);
    word("hr", (DWORD)((CALL3)SLOT(dd[0], 7))(dd[0], source, &copy));
    word("release", release(copy));
    word("lock", (DWORD)try_open(source));
    word("pixel", load((BYTE *)got[9], 4));
    word("unlock", close_pixels(source));
    put("\r\n");
}

void entry(void) {
    DWORD what;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddkept: start\r\n");
    open_all(EX);
    dropped(PLAIN | SYSTEM);
    dropped(PLAIN | VIDEO);
    for (what = 0; what < 5; what++) {
        kept(PLAIN | SYSTEM, what);
        kept(PLAIN | VIDEO, what);
    }
    put("ddkept: exit\r\n");
    ExitProcess(42);
}
