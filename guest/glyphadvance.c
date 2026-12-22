/*
 * 等幅の MS Gothic の平均と最大の幅と、全角と半角の送り幅と字の形を、半角の幅に端数の出る高さ 17 で CP932 の全ての字について確かめるゲスト。
 * 先のバイトごとに 1 行で、形と黒い箱だけ (送り幅を除く) の FNV-1a と、送り幅の続き (幅 x 続く字の数) を書く。
 *
 * 半角の中点 (U+FF65) は尋ねない: Windows は等幅の面のこの字だけを、msgothic.ttc でなくつないだ別のフォントから描く。
 */
#include "out.h"
#define LEFT_OUT 0xFF65u
#include "glyphs.h"

IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);

typedef struct {
    int width;
    DWORD count;
} RUN;

static void flush(const RUN *run) {
    if (run->count != 0) {
        put(" ");
        put_hex((DWORD)run->width);
        put("x");
        put_hex(run->count);
    }
}

/* 字 ch の形と黒い箱を hash に足し、送り幅を run に続ける。 */
static DWORD advanced(HDC dc, DWORD hash, WCHAR ch, RUN *run) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
    DWORD need = GetGlyphOutlineW(dc, ch, GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    if (run->count != 0 && run->width != metrics.inc_x) {
        flush(run);
        run->count = 0;
    }
    run->width = metrics.inc_x;
    run->count++;
    metrics.inc_x = 0;
    hash = fold(hash, &metrics, sizeof(metrics));
    if (need == 0 || need > ROOM) {
        return hash;
    }
    GetGlyphOutlineW(dc, ch, GGO_GRAY8_BITMAP, &metrics, need, buffer, IDENTITY);
    return fold(hash, buffer, need);
}

static void sweep(HDC dc, int height) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, 400, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS Gothic");
    HGDIOBJ old = SelectObject(dc, font);
    DWORD lead;
    LONG metrics[15];
    GetTextMetricsA(dc, metrics);
    put("height=");
    put_hex((DWORD)height);
    put(" average=");
    put_hex((DWORD)metrics[5]);
    put(" maximum=");
    put_hex((DWORD)metrics[6]);
    put("\r\n");
    for (lead = 0; lead <= 0xFC; lead = next_lead(lead)) {
        RUN run = { 0, 0 };
        DWORD hash = NOTHING;
        DWORD trail;
        put("  lead=");
        put_hex(lead);
        for (trail = lead == 0 ? 0x20 : 0x40; trail <= 0xFC; trail++) {
            WCHAR wide = decoded(lead, trail);
            if (wide != 0 && wide != LEFT_OUT) {
                hash = advanced(dc, hash, wide, &run);
            }
        }
        flush(&run);
        put(" hash=");
        put_hex(hash);
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphadvance: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, 17);
    DeleteDC(dc);
    put("glyphadvance: end\r\n");
    ExitProcess(42);
}
