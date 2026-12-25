/*
 * DirectDraw の面・色表・クリッパの方法へ渡す旗の全てのビットと、転送の効果 (DDBLTFX) の答え。
 *
 * 旗を一ビットずつ渡し、答えと転送先の画素を書く。面はシステムメモリの 32・16・8 ビットで、表示のドライバーに依らない。
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "ddbits.h"

static void blt(void *to, void *from, DWORD bits, const char *name, DWORD flags, int with_fx) {
    HRESULT hr;
    bytes(from, bits, 0x31, 0);
    bytes(to, bits, 0xc5, 0);
    hr = ((BLT)SLOT(to, 5))(to, NULL, from, NULL, flags, with_fx ? fx : NULL);
    put("  ");
    put(name);
    word("flags", flags);
    word("effects", with_fx ? fx[1] : 0);
    word("rop", with_fx ? fx[2] : 0);
    word("hr", (DWORD)hr);
    bytes(to, bits, 0, 1);
    put("\r\n");
}

static void reset_fx(void) {
    clear(fx, 25);
    fx[20] = 0x12345678;
}

static void transfers(void *dd, DWORD bits) {
    static const DWORD ROPS[] = {0xcc0020, 0x000042, 0xff0062, 0x330008, 0x660046, 0x8800c6, 0xee0086, 0x550009, 0xaa0029, 0x1100a6, 0x440328, 0xbb0226, 0xc000ca, 0};
    void *to = surface(dd, bits);
    void *from = surface(dd, bits);
    DWORD bit;
    DWORD key[2];
    line("blt", bits);
    for (bit = 1; bit != 0; bit <<= 1) {
        reset_fx();
        blt(to, from, bits, "flag", bit, 1);
    }
    for (bit = 1; bit != 0; bit <<= 1) {
        reset_fx();
        fx[1] = bit;
        blt(to, from, bits, "effect", 0x800, 1);
    }
    for (bit = 0; bit < sizeof ROPS / sizeof ROPS[0]; bit++) {
        reset_fx();
        fx[2] = ROPS[bit];
        blt(to, from, bits, "rop", 0x20000, 1);
    }
    /* 塗りつぶしと、転送元か鏡映の組。 */
    reset_fx();
    blt(to, from, bits, "fill.source", 0x400, 1);
    fx[1] = 2;
    blt(to, from, bits, "fill.mirror", 0x400 | 0x800, 1);
    reset_fx();
    fx[2] = 0xcc0020;
    blt(to, from, bits, "fill.rop", 0x400 | 0x20000, 1);
    /* 範囲のある転送元のキーの差し替え。 */
    reset_fx();
    fx[23] = 0;
    fx[24] = 0xffffffff;
    blt(to, from, bits, "key.range", 0x10000, 1);
    /* DDBLTFX の要らない旗で DDBLTFX が無い。 */
    blt(to, from, bits, "plain.nofx", 0x1000000, 0);
    /* 色のキー。 */
    for (bit = 0; bit < 32; bit++) {
        HRESULT hr;
        key[0] = 0x5a6b7c8d;
        key[1] = 0x5a6b7c8d;
        hr = ((CALL3)SLOT(from, 29))(from, 1u << bit, key);
        put("  setkey");
        word("flags", 1u << bit);
        word("hr", (DWORD)hr);
        key[0] = key[1] = 0x5a5a5a5a;
        hr = ((CALL3)SLOT(from, 16))(from, 8, key);
        word("get", (DWORD)hr);
        word("low", key[0]);
        word("high", key[1]);
        key[0] = key[1] = 0x5a5a5a5a;
        hr = ((CALL3)SLOT(from, 16))(from, 1u << bit, key);
        word("same", (DWORD)hr);
        word("low", key[0]);
        put("\r\n");
        ((CALL3)SLOT(from, 29))(from, 8, NULL);
    }
    for (bit = 0; bit < 4; bit++) {
        static const DWORD LOWS[] = {0x10, 0x10, 0x20, 0x12345678};
        static const DWORD HIGHS[] = {0x10, 0x20, 0x10, 0x9abcdef0};
        DWORD space;
        for (space = 8; space <= 9; space++) {
            HRESULT hr;
            key[0] = LOWS[bit];
            key[1] = HIGHS[bit];
            hr = ((CALL3)SLOT(from, 29))(from, space, key);
            put("  setkey.range");
            word("flags", space);
            word("low", LOWS[bit]);
            word("high", HIGHS[bit]);
            word("hr", (DWORD)hr);
            key[0] = key[1] = 0x5a5a5a5a;
            word("get", (DWORD)((CALL3)SLOT(from, 16))(from, 8, key));
            word("low", key[0]);
            word("high", key[1]);
            put("\r\n");
            ((CALL3)SLOT(from, 29))(from, 8, NULL);
        }
    }
    for (bit = 1; bit != 0; bit <<= 1) {
        bytes(from, bits, 0x31, 0);
        bytes(to, bits, 0xc5, 0);
        put("  fast");
        word("flags", bit);
        word("hr", (DWORD)((FAST)SLOT(to, 7))(to, 0, 0, from, NULL, bit));
        bytes(to, bits, 0, 1);
        put("\r\n");
    }
    for (bit = 1; bit != 0; bit <<= 1) {
        HRESULT hr;
        clear(desc, 31);
        hr = ((LOCK)SLOT(to, 25))(to, NULL, desc, bit, NULL);
        put("  lock");
        word("flags", bit);
        word("hr", (DWORD)hr);
        word("desc", desc[1]);
        put("\r\n");
        if (hr == 0) {
            ((CALL2)SLOT(to, 32))(to, NULL);
        }
    }
    clear(desc, 31);
    line("  lock.event", (DWORD)((LOCK)SLOT(to, 25))(to, NULL, desc, 1, (HANDLE)4));
    ((CALL2)SLOT(to, 32))(to, NULL);
    ((CALL1)SLOT(from, 2))(from);
    ((CALL1)SLOT(to, 2))(to);
}

static void palettes(void *dd) {
    static DWORD colors[256];
    DWORD got[2];
    DWORD bit;
    void *made;
    put("palette\r\n");
    for (bit = 1; bit != 0; bit <<= 1) {
        HRESULT hr;
        made = NULL;
        hr = ((MAKEPAL)SLOT(dd, 5))(dd, bit, colors, &made, NULL);
        put("  create");
        word("caps", bit);
        word("hr", (DWORD)hr);
        if (made != NULL) {
            DWORD caps = 0x5a5a5a5a;
            ((CALL2)SLOT(made, 3))(made, &caps);
            word("got", caps);
            ((CALL1)SLOT(made, 2))(made);
        }
        put("\r\n");
    }
    made = NULL;
    ((MAKEPAL)SLOT(dd, 5))(dd, 0x44, colors, &made, NULL);
    for (bit = 1; bit != 0; bit <<= 1) {
        got[0] = 0x01020304;
        got[1] = 0x05060708;
        put("  entries");
        word("flags", bit);
        word("set", (DWORD)((ENTRIES)SLOT(made, 6))(made, bit, 7, 2, got));
        got[0] = got[1] = 0x5a5a5a5a;
        word("get", (DWORD)((ENTRIES)SLOT(made, 4))(made, bit, 7, 2, got));
        word("first", got[0]);
        word("second", got[1]);
        put("\r\n");
    }
    ((CALL1)SLOT(made, 2))(made);
}

void entry(void) {
    void *dd = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddflags: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_V7, NULL));
    line("level", (DWORD)((LEVEL)SLOT(dd, 20))(dd, NULL, 8));
    palettes(dd);
    transfers(dd, 32);
    transfers(dd, 16);
    transfers(dd, 8);
    put("ddflags: exit\r\n");
    ExitProcess(42);
}
