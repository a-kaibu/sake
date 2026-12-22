/*
 * DuplicateSurface の作る面と、元の面の画素を分け合うこと。
 *
 * Windows では、写しか元の面を Lock した後の描画と、写しを使った後の解放がプロセスを終わらせることがある (アクセス違反)。
 * どの場合も、終わらない使い方だけを書く。
 */
#include "ddpix.h"

typedef HRESULT(WINAPI *DATA)(void *self, const GUID *tag, const void *data, DWORD size, DWORD flags);
typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const DWORD *entries, void **made, void *outer);

static const struct form RGB32 = IS_RGB32;
static DWORD fx[25];

/* 場所 `caps` の面と写しを作り、`what` の使い方をして、元の面の画素を書く。面は解放しない。 */
static void copied(DWORD caps, DWORD what) {
    void *source = made(&RGB32, caps, 8, 8);
    void *copy = NULL;
    HANDLE dc = NULL;
    DWORD i;
    store(open_pixels(source), 4, 0x11223344u);
    close_pixels(source);
    word("caps", caps);
    word("what", what);
    word("hr", (DWORD)((CALL3)SLOT(dd[0], 7))(dd[0], source, &copy));
    clear(0x7c);
    word("desc", (DWORD)((CALL2)SLOT(copy, 22))(copy, desc));
    word("flags", desc[1]);
    word("caps", desc[26]);
    word("pitch", desc[4]);
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[20] = 0x55667788u;
    if (what == 1) {
        word("fill", (DWORD)((BLT)SLOT(copy, 5))(copy, NULL, NULL, NULL, 0x400, fx));
    } else if (what == 2) {
        word("from", (DWORD)((BLT)SLOT(source, 5))(source, NULL, copy, NULL, 0, NULL));
    } else if (what == 3) {
        word("dc", (DWORD)((CALL2)SLOT(copy, 17))(copy, &dc));
        word("release", (DWORD)((CALL2)SLOT(copy, 26))(copy, dc));
    } else if (what == 4) {
        word("release", release(copy));
    }
    word("lock", (DWORD)try_open(source));
    word("pixel", load((BYTE *)got[9], 4));
    word("unlock", close_pixels(source));
    put("\r\n");
}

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

void entry(void) {
    DWORD what;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddcopies: start\r\n");
    open_all(EX);
    for (what = 0; what < 5; what++) {
        copied(PLAIN | SYSTEM, what);
        copied(PLAIN | VIDEO, what);
    }
    for (what = 0; what < 5; what++) {
        kept(PLAIN | SYSTEM, what);
        kept(PLAIN | VIDEO, what);
    }
    put("ddcopies: exit\r\n");
    ExitProcess(42);
}
