/*
 * 間を空けた字の形をまとめて FNV-1a にする道具。glyphrows.h と glyphsweep.h が使う。
 */
#include "glyphs.h"

/* 字 ch の必要な大きさ・GLYPHMETRICS・書かれた全てのバイトをハッシュに足す。 */
static DWORD glyph(HDC dc, DWORD hash, WCHAR ch, UINT format) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
    DWORD need = GetGlyphOutlineW(dc, ch, format, &metrics, 0, NULL, IDENTITY);
    hash = fold(hash, &need, sizeof(need));
    hash = fold(hash, &metrics, sizeof(metrics));
    if (need != 0 && need <= ROOM) {
        DWORD got = GetGlyphOutlineW(dc, ch, format, &metrics, need, buffer, IDENTITY);
        hash = fold(hash, &got, sizeof(got));
        hash = fold(hash, &metrics, sizeof(metrics));
        hash = fold(hash, buffer, need);
    }
    return hash;
}

/* 先のバイト lead の字を step 字ごとに 1 字、ハッシュに足す。seen は通しの字の番号、count は足した字の数。 */
static DWORD row(HDC dc, DWORD hash, DWORD lead, UINT format, DWORD step, DWORD *seen, DWORD *count) {
    DWORD trail;
    for (trail = lead == 0 ? 0x20 : 0x40; trail <= 0xFC; trail++) {
        WCHAR wide = decoded(lead, trail);
        if (wide == 0) {
            continue;
        }
        if ((*seen)++ % step == 0 && wide != LEFT_OUT) {
            hash = glyph(dc, hash, wide, format);
            (*count)++;
        }
    }
    return hash;
}
