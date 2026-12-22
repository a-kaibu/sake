/*
 * GetUniquenessValue の値が、面のどの操作でいくつ増えるか。操作の前後の値の差と、作った直後の値を書く。
 *
 * 面はどれもシステムメモリに置くので、表示のドライバーに依らない。
 */
#include "ddpix.h"

typedef HRESULT(WINAPI *FAST)(void *self, DWORD x, DWORD y, void *source, DWORD *from, DWORD flags);
typedef HRESULT(WINAPI *CLIPPER_MAKER)(void *self, DWORD flags, void **clipper, void *outer);
typedef HRESULT(WINAPI *PALETTE_MAKER)(void *self, DWORD flags, void *entries, void **palette, void *outer);

static const struct form RGB565 = IS_RGB565;
static const struct form PAL8 = IS_PAL8;
static void *to;
static void *from;

static DWORD value_of(void *surface) {
    DWORD value = 0x5a5a5a5a;
    ((CALL2)SLOT(surface, 43))(surface, &value);
    return value;
}

static DWORD last_to;
static DWORD last_from;

static void row(const char *name, HRESULT hr) {
    DWORD now_to = value_of(to);
    DWORD now_from = value_of(from);
    put(name);
    word("hr", (DWORD)hr);
    word("to", now_to - last_to);
    word("from", now_from - last_from);
    put("\r\n");
    last_to = now_to;
    last_from = now_from;
}

static HRESULT locked(DWORD *part, DWORD flags) {
    clear(0x7c);
    return ((LOCK)SLOT(to, 25))(to, part, desc, flags, NULL);
}

static void opened(const char *name, DWORD *part, DWORD flags) {
    row(name, locked(part, flags));
    row("  unlock", ((CALL2)SLOT(to, 32))(to, part));
}

static void copies(void) {
    static DWORD part[4] = {2, 1, 10, 6};
    static DWORD empty[4] = {2, 1, 2, 6};
    DWORD fx[25];
    DWORD i;
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    row("blt", ((BLT)SLOT(to, 5))(to, NULL, from, NULL, BLT_WAIT, NULL));
    row("blt part", ((BLT)SLOT(to, 5))(to, part, from, part, BLT_WAIT, NULL));
    row("blt grow", ((BLT)SLOT(to, 5))(to, NULL, from, part, BLT_WAIT, NULL));
    row("blt fill", ((BLT)SLOT(to, 5))(to, part, NULL, NULL, BLT_WAIT | 0x400, fx));
    row("blt none", ((BLT)SLOT(to, 5))(to, NULL, NULL, NULL, BLT_WAIT, NULL));
    row("blt empty", ((BLT)SLOT(to, 5))(to, empty, from, empty, BLT_WAIT, NULL));
    row("blt self", ((BLT)SLOT(to, 5))(to, part, to, part, BLT_WAIT, NULL));
    row("fast", ((FAST)SLOT(to, 7))(to, 0, 0, from, NULL, 0x10));
    row("fast part", ((FAST)SLOT(to, 7))(to, 4, 2, from, part, 0x10));
    row("fast past", ((FAST)SLOT(to, 7))(to, 12, 2, from, part, 0x10));
}

static void others(void) {
    static BYTE entries[1024];
    static const GUID TAG = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};
    DWORD key[2] = {0x222, 0x222};
    HANDLE dc = NULL;
    void *clipper = NULL;
    void *palette = NULL;
    void *copy = NULL;
    row("getdc", ((CALL2)SLOT(to, 17))(to, &dc));
    row("getdc twice", ((CALL2)SLOT(to, 17))(to, &dc));
    row("releasedc", ((CALL2)SLOT(to, 26))(to, dc));
    row("key", ((CALL3)SLOT(to, 29))(to, (void *)8, key));
    row("unkey", ((CALL3)SLOT(to, 29))(to, (void *)8, NULL));
    ((CLIPPER_MAKER)SLOT(dd[0], 4))(dd[0], 0, &clipper, NULL);
    row("clipper", ((CALL2)SLOT(to, 28))(to, clipper));
    row("unclipper", ((CALL2)SLOT(to, 28))(to, NULL));
    ((PALETTE_MAKER)SLOT(dd[0], 5))(dd[0], 0x44, entries, &palette, NULL);
    row("palette", ((CALL2)SLOT(to, 31))(to, palette));
    row("unpalette", ((CALL2)SLOT(to, 31))(to, NULL));
    row("lost", ((CALL1)SLOT(to, 24))(to));
    row("restore", ((CALL1)SLOT(to, 27))(to));
    row("restore all", ((CALL1)SLOT(dd[0], 25))(dd[0]));
    row("pagelock", ((CALL2)SLOT(to, 37))(to, NULL));
    row("pageunlock", ((CALL2)SLOT(to, 38))(to, NULL));
    row("describe", ((CALL2)SLOT(to, 22))(to, desc));
    row("attach", ((CALL2)SLOT(to, 3))(to, from));
    row("detach", ((CALL3)SLOT(to, 8))(to, NULL, NULL));
    row("tag", ((HRESULT(WINAPI *)(void *, const GUID *, const void *, DWORD, DWORD))SLOT(to, 40))(to, &TAG, entries, 4, 0));
    row("change", ((CALL1)SLOT(to, 44))(to));
    row("duplicate", ((CALL3)SLOT(dd[0], 7))(dd[0], to, &copy));
    if (copy != NULL) {
        word("copy", value_of(copy));
        put("\r\n");
        release(copy);
    }
    row("released", 0);
    release(clipper);
    release(palette);
}

static void kind_of(const struct form *form) {
    static DWORD part[4] = {2, 1, 10, 6};
    put(form->name);
    to = made(form, PLAIN | SYSTEM, 16, 8);
    from = made(form, PLAIN | SYSTEM, 16, 8);
    last_to = value_of(to);
    last_from = value_of(from);
    word("to", last_to);
    word("from", last_from);
    put("\r\n");
    opened("lock", NULL, 1);
    opened("lock part", part, 1);
    opened("lock read", NULL, 0x11);
    opened("lock write", NULL, 0x21);
    row("lock flags", locked(NULL, 0x80000000u));
    row("unlock none", ((CALL2)SLOT(to, 32))(to, NULL));
    locked(NULL, 1);
    row("lock again", 0);
    row("lock twice", locked(NULL, 1));
    row("blt locked", ((BLT)SLOT(to, 5))(to, NULL, from, NULL, BLT_WAIT, NULL));
    ((CALL2)SLOT(to, 32))(to, NULL);
    row("unlocked", 0);
    copies();
    others();
    release(to);
    release(from);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddunique: start\r\n");
    open_all(EX);
    kind_of(&RGB565);
    kind_of(&PAL8);
    end_all();
    put("ddunique: exit\r\n");
    ExitProcess(42);
}
