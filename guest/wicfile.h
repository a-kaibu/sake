/* 絵のファイルを読むゲストの共通の手順: メモリのファイルから流れとデコーダーを作り、一つ目の絵の中身を書く。 */
#ifndef SAKE_GUEST_WICFILE_H
#define SAKE_GUEST_WICFILE_H

#include "wic.h"

static void *wic;

static inline void put_double(const DWORD *words) {
    put_hex(words[1]);
    put(":");
    put_hex(words[0]);
}

/* メモリの上のファイルのデコーダー。作れなければ NULL。 */
static inline void *decoder_of(const void *data, DWORD size) {
    void *stream = NULL, *decoder = FILL;
    HRESULT hr;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, data, size);
    SetLastError(MARK);
    hr = show("  decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    RELEASE(stream);
    SetLastError(MARK);
    if (hr != 0) {
        line("  out", placed(decoder));
        return NULL;
    }
    return decoder;
}

/* 絵の大きさ・形式・解像度を一行に書く。 */
static inline void outline(void *frame, DWORD *w, DWORD *h, DWORD *bits) {
    DWORD dpi[4] = {FILLED, FILLED, FILLED, FILLED};
    GUID format;
    int i;
    *w = *h = FILLED;
    *bits = 0;
    fill(&format, 0xcc, 16);
    show("  size", CALL2(frame, GET_SIZE, w, h));
    show("  format", CALL1(frame, GET_FORMAT, &format));
    show("  resolution", CALL2(frame, GET_RESOLUTION, &dpi[0], &dpi[2]));
    put("  is=");
    put_hex(*w);
    put(",");
    put_hex(*h);
    put(" ");
    put_format(&format);
    put(" ");
    put_double(&dpi[0]);
    put(" ");
    put_double(&dpi[2]);
    put("\r\n");
    for (i = 0; i < FORMATS; i++) {
        if (same_guid(&format, &formats[i].guid)) {
            *bits = formats[i].bits;
        }
    }
}

/* 源のパレット (種類・色の数・色)。 */
static inline void colors_at(void *source, DWORD slot) {
    void *palette = NULL;
    static DWORD colors[256];
    DWORD count = 0, type = FILLED, got = 0;
    CALL1(wic, NEW_PALETTE, &palette);
    SetLastError(MARK);
    if (show("  palette", CALL1(source, slot, palette)) == 0) {
        CALL1(palette, PALETTE_TYPE, &type);
        CALL1(palette, PALETTE_COUNT, &count);
        CALL3(palette, PALETTE_COLORS, 256, colors, &got);
        line("  type", type);
        line("  count", count);
        bytes("  colors", colors, (got > 8 ? 8 : got) * 4);
    }
    RELEASE(palette);
    SetLastError(MARK);
}

#define colors_of(source) colors_at(source, COPY_PALETTE)

/* 絵の左上の 8x4 までの画素。 */
static inline void corner(void *source, DWORD w, DWORD h, DWORD bits) {
    unsigned char pixels[256];
    WICRECT rect;
    DWORD row;
    rect.x = rect.y = 0;
    rect.w = (int)(w > 8 ? 8 : w);
    rect.h = (int)(h > 4 ? 4 : h);
    row = ((DWORD)rect.w * bits + 7) / 8;
    fill(pixels, 0xcc, sizeof pixels);
    show("  copy", CALL4(source, COPY_PIXELS, &rect, row, row * (DWORD)rect.h, pixels));
    bytes("  pixels", pixels, row * (DWORD)rect.h);
}

#endif
