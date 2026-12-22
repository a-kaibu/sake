/*
 * 8 ビットの DIB に描いた字の形を測るゲスト (widefont.c・bigfont.c) に共通の、文字の寸法と、描く先の DC。
 */
#ifndef SAKE_FONTDIB_H
#define SAKE_FONTDIB_H

#include "widefont.h"

/* 文字 `unit` の ABC の幅と文字の寸法。最後のエラーは GetTextExtentPoint32W のものが残る。 */
static void sizes(HDC dc, const char *name, WCHAR unit) {
    DWORD widths[3] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
    LONG size[2] = {-1, -1};
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = (DWORD)GetCharABCWidthsFloatW(dc, unit, unit, widths);
    put(name);
    put(".abc=");
    put_hex(got);
    put(" a=");
    put_hex(widths[0]);
    put(" b=");
    put_hex(widths[1]);
    put(" c=");
    put_hex(widths[2]);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    got = (DWORD)GetTextExtentPoint32W(dc, &unit, 1, size);
    error = GetLastError();
    put(" extent=");
    put_hex(got);
    put(" cx=");
    put_hex((DWORD)size[0]);
    put(" cy=");
    put_hex((DWORD)size[1]);
    SetLastError(error);
}

/* 幅 `width`・高さ `height` (上の行から) の、色の表が白から黒へ並ぶ 8 ビットの DIB を選んだメモリ DC。画素は `pixels`。 */
static HDC gray_dc(LONG width, LONG height) {
    BITMAPINFO256 *info = (BITMAPINFO256 *)bitmap_info;
    HDC dc;
    DWORD i;
    info->header.size = 40;
    info->header.width = width;
    info->header.height = -height;
    info->header.planes = 1;
    info->header.bit_count = 8;
    info->header.clr_used = 256;
    for (i = 0; i < 256; i++) {
        BYTE level = (BYTE)(255u - i);
        info->colors[i].blue = level;
        info->colors[i].green = level;
        info->colors[i].red = level;
        info->colors[i].reserved = 0;
    }
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, info, DIB_RGB_COLORS, (LPVOID *)&pixels, NULL, 0));
    return dc;
}

#endif
