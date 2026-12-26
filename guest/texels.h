/*
 * テクスチャを描いて測る検査 (d3d7text.c・d3d6mode.c) の共通の部品: 形式ごとに同じ模様を置いた面。
 */
#ifndef SAKE_GUEST_TEXELS_H
#define SAKE_GUEST_TEXELS_H

#include "ddpix.h"

#define TEXELS 4

typedef HRESULT(WINAPI *PALETTE_MAKER)(void *self, DWORD flags, void *entries, void **made, void *outer);

static const struct form TEXTURES[7] = {IS_RGB32, IS_ARGB32, IS_RGB565, IS_A1RGB5, IS_RGB555, IS_A4RGB4, IS_PAL8};
static const DWORD PATTERN[TEXELS * TEXELS] = {
    0xff102030u, 0x80f04080u, 0x40a0c0e0u, 0xff3060f0u, 0x00ff8040u, 0xffffffffu, 0xc0208060u, 0x20c01010u,
    0xffe0e020u, 0x9040a0ffu, 0xff000000u, 0x7090d050u, 0xff6010b0u, 0x30ffc080u, 0xff20f0a0u, 0xe0807060u,
};
static void *image;
static void *palette;

/* 模様の `index` 番目の画素の、形式 `form` の値。パレットの形式では番号。 */
static DWORD packed(DWORD index, DWORD form) {
    DWORD color = PATTERN[index];
    switch (form) {
    case 2:
        return (color >> 8 & 0xf800) | (color >> 5 & 0x7e0) | (color >> 3 & 0x1f);
    case 3:
    case 4:
        return (form == 3 ? color >> 16 & 0x8000 : 0) | (color >> 9 & 0x7c00) | (color >> 6 & 0x3e0) | (color >> 3 & 0x1f);
    case 5:
        return (color >> 16 & 0xf000) | (color >> 12 & 0xf00) | (color >> 8 & 0xf0) | (color >> 4 & 0xf);
    case 6:
        return index;
    default:
        return color;
    }
}

static DWORD bytes_of(DWORD form) {
    return TEXTURES[form].format[2] / 8;
}

/* 段の `level` 番目の面に、`first` から始まる模様を置く。 */
static void paint(void *surface, DWORD form, DWORD side, DWORD first) {
    BYTE *pixels = open_pixels(surface);
    DWORD i;
    for (i = 0; i < side * side; i++) {
        store(pixels + i / side * got[4] + i % side * bytes_of(form), bytes_of(form), packed((first + i) % (TEXELS * TEXELS), form));
    }
    close_pixels(surface);
}

/* 模様を置いた、システムメモリの面。版 `root` の DirectDraw で作る。 */
static void open_image(DWORD root, DWORD form) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, TEXELS, TEXELS, 0, {TEXTURE | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = TEXTURES[form].format[i];
    }
    hr = make(root, &wanted, &image);
    if (hr != 0) {
        word("make", (DWORD)hr);
        ExitProcess(1);
    }
    paint(image, form, TEXELS, 0);
    if (form == 6) {
        static DWORD entries[256];
        for (i = 0; i < TEXELS * TEXELS; i++) {
            DWORD color = PATTERN[i];
            entries[i] = (color >> 16 & 0xff) | (color & 0xff00) | (color & 0xff) << 16;
        }
        ((PALETTE_MAKER)SLOT(dd[root], 5))(dd[root], 0x44, entries, &palette, NULL);
        word("palette", (DWORD)((CALL2)SLOT(image, 31))(image, palette));
    }
}

__attribute__((unused)) static void close_image(void) {
    word("end", release(image));
    if (palette != NULL) {
        word("end", release(palette));
        palette = NULL;
    }
    put("\r\n");
}

/* 転送元のカラーキーを、模様の `index` 番目の画素の値にする。 */
__attribute__((unused)) static void key_image(DWORD form, DWORD index) {
    DWORD key[2];
    key[0] = key[1] = packed(index, form);
    word("key", (DWORD)((CALL3)SLOT(image, 29))(image, (void *)8, key));
}

#endif
