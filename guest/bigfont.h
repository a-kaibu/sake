/*
 * 大きい書体を測るゲスト (meiryow.c・bigfont.c) に共通の、書体の寸法の出力。
 */
#ifndef SAKE_BIGFONT_H
#define SAKE_BIGFONT_H

#include "widefont.h"

/* 書体 `font` を `dc` に選び、その寸法を書く。 */
static void big_metrics(const char *name, HDC dc, HGDIOBJ font) {
    put("font.");
    put(name);
    put("\r\n");
    line("made", font != NULL);
    SelectObject(dc, font);
    outline_metrics(dc);
}

#endif
