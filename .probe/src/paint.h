/* gui のゲストが使う user32 の描画の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_PAINT_H
#define SAKE_GUEST_PAINT_H

#include "gdi.h"

typedef struct {
    HDC hdc;
    BOOL erase;
    RECT paint;
    BOOL restore;
    BOOL inc_update;
    BYTE reserved[32];
} PAINTSTRUCT;

#define MM_WOM_DONE 0x03BDu

IMPORT HDC WINAPI BeginPaint(HWND hwnd, PAINTSTRUCT *paint);
IMPORT BOOL WINAPI EndPaint(HWND hwnd, const PAINTSTRUCT *paint);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#endif
