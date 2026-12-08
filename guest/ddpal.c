/*
 * DirectDraw の色表の縦断シナリオ: 深さごとの色表 (1・2・4・8 ビット) の作成と caps の答え、
 * 色の数を超える範囲の読み出しの誤り、8 ビットで ALLOW256 でなければ最初は黒・最後は白に
 * 強制されること、ALLOW256 なら強制されないこと、誤りの答え (深さが無い・2 つある、PRIMARY、
 * 8 ビット以外の ALLOW256、8 ビットの 8BITENTRIES)、色の書き込みと読み出しを書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDPCAPS_4BIT 0x1u
#define DDPCAPS_8BITENTRIES 0x2u
#define DDPCAPS_8BIT 0x4u
#define DDPCAPS_INITIALIZE 0x8u
#define DDPCAPS_PRIMARYSURFACE 0x10u
#define DDPCAPS_ALLOW256 0x40u
#define DDPCAPS_1BIT 0x100u
#define DDPCAPS_2BIT 0x200u
#define DDPCAPS_ALPHA 0x400u

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

/* 決まった種から色を並べる (xorshift32)。 */
static void colors(PALETTEENTRY *entries, DWORD count, DWORD seed) {
    DWORD i;
    DWORD at = seed ? seed : 1;
    for (i = 0; i < count; i++) {
        at ^= at << 13;
        at ^= at >> 17;
        at ^= at << 5;
        entries[i].red = (BYTE)at;
        entries[i].green = (BYTE)(at >> 8);
        entries[i].blue = (BYTE)(at >> 16);
        entries[i].flags = 0;
    }
}

/* 色表を作り、caps と最初・最後の色を書く。失敗なら hr を書く。 */
static PALETTE *make(const char *name, DD *dd, DWORD flags, DWORD seed) {
    PALETTEENTRY input[256];
    PALETTE *palette = NULL;
    HRESULT hr;
    colors(input, 256, seed);
    hr = dd->vtbl->create_palette(dd, flags, input, &palette, NULL);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put("\r\n");
    if (hr != DD_OK) {
        return NULL;
    }
    {
        DWORD caps = 0;
        palette->vtbl->get_caps(palette, &caps);
        put(name);
        put(".caps=");
        put_hex(caps);
        put("\r\n");
    }
    return palette;
}

/* GetEntries の答えと、読んだ色の最初と最後を書く。 */
static void entries(const char *name, PALETTE *palette, DWORD base, DWORD count) {
    PALETTEENTRY out[256];
    HRESULT hr;
    DWORD last = count ? count - 1 : 0;
    zero(out, sizeof out);
    hr = palette->vtbl->get_entries(palette, 0, base, count, out);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    if (hr == DD_OK && count != 0) {
        put(" first=");
        put_hex((DWORD)out[0].red | ((DWORD)out[0].green << 8) | ((DWORD)out[0].blue << 16) | ((DWORD)out[0].flags << 24));
        put(" last=");
        put_hex((DWORD)out[last].red | ((DWORD)out[last].green << 8) | ((DWORD)out[last].blue << 16) | ((DWORD)out[last].flags << 24));
    }
    put("\r\n");
}

void entry(void) {
    DD *dd = NULL;
    PALETTE *palette;
    PALETTEENTRY input[256];
    PALETTE *release[8];
    DWORD release_count = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddpal: start\r\n");
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        put("create failed\r\n");
        ExitProcess(1);
    }
    line("create", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8 /*DDSCL_NORMAL*/));

    /* 深さごとの色表。 */
    palette = make("pal1bit", dd, DDPCAPS_1BIT, 22);
    if (palette) {
        entries("pal1bit.all2", palette, 0, 2);
        entries("pal1bit.over", palette, 0, 3);
        entries("pal1bit.late", palette, 1, 2);
        release[release_count++] = palette;
    }
    palette = make("pal2bit", dd, DDPCAPS_2BIT, 15);
    if (palette) {
        entries("pal2bit.all4", palette, 0, 4);
        entries("pal2bit.over", palette, 0, 5);
        release[release_count++] = palette;
    }
    palette = make("pal4bit", dd, DDPCAPS_4BIT, 24);
    if (palette) {
        entries("pal4bit.all16", palette, 0, 16);
        entries("pal4bit.over", palette, 0, 17);
        release[release_count++] = palette;
    }
    palette = make("pal8bit", dd, DDPCAPS_8BIT, 29);
    if (palette) {
        /* 最初は黒 (000000)・最後は白 (ffffff) に強制される。 */
        entries("pal8bit.edge", palette, 0, 256);
        entries("pal8bit.end", palette, 255, 1);
        release[release_count++] = palette;
    }
    palette = make("pal8allow", dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, 30);
    if (palette) {
        /* 強制されない: 種の色がそのまま。 */
        entries("pal8allow.edge", palette, 0, 256);
        release[release_count++] = palette;
    }
    palette = make("pal8alpha", dd, DDPCAPS_8BIT | DDPCAPS_ALPHA, 34);
    if (palette) {
        release[release_count++] = palette;
    }
    palette = make("pal4init", dd, DDPCAPS_4BIT | DDPCAPS_INITIALIZE | DDPCAPS_8BITENTRIES, 24);
    if (palette) {
        release[release_count++] = palette;
    }

    /* 誤りの答え。 */
    make("bad.nodepth", dd, DDPCAPS_ALLOW256, 2);
    make("bad.none", dd, 0, 1);
    make("bad.twodepth", dd, DDPCAPS_1BIT | DDPCAPS_8BIT, 38);
    make("bad.primary", dd, DDPCAPS_8BIT | DDPCAPS_PRIMARYSURFACE, 33);
    make("bad.allow1bit", dd, DDPCAPS_1BIT | DDPCAPS_ALLOW256, 9);
    make("bad.8entries8bit", dd, DDPCAPS_8BIT | DDPCAPS_8BITENTRIES, 31);

    /* 色の書き込みと読み出し。 */
    palette = make("palset", dd, DDPCAPS_4BIT, 40);
    if (palette) {
        colors(input, 16, 99);
        line("palset.set", (DWORD)palette->vtbl->set_entries(palette, 0, 2, 4, input));
        entries("palset.read", palette, 2, 4);
        line("palset.over", (DWORD)palette->vtbl->set_entries(palette, 0, 14, 4, input));
        release[release_count++] = palette;
    }

    while (release_count != 0) {
        release_count--;
        palette = release[release_count];
        line("release", (DWORD)palette->vtbl->release(palette));
    }
    line("release.dd", (DWORD)dd->vtbl->release(dd));
    put("ddpal: end\r\n");
    ExitProcess(42);
}
