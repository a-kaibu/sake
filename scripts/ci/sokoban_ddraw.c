/* sake の通常ウィンドウに、盤面を DirectDraw 7 の Blt で表示する。
 * 主面へのキー付きの Blt は Windows が断る (guest/ddprimary.golden の key) ので、裏の面で重ねてから主面へ写す。 */
#include "sokoban_board.h"
#include "ddraw.h"

static DD *dd;
static SURFACE *primary;
static SURFACE *board;
static SURFACE *back;
static CLIPPER *clipper;

void board_open(HWND window) {
    static const GUID iid = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
    static DDSURFACEDESC2 screen = {
        .size = sizeof screen, .flags = DDSD_CAPS, .caps.caps = DDSCAPS_PRIMARYSURFACE,
    };
    static DDSURFACEDESC2 image = {
        .size = sizeof image,
        .flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        .width = COLS, .height = ROWS,
        .caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY,
        .format = {
            .size = sizeof(DDPIXELFORMAT), .flags = DDPF_RGB, .bit_count = 32,
            .red_mask = 0xff0000, .green_mask = 0xff00, .blue_mask = 0xff,
        },
    };
    if (DirectDrawCreateEx(NULL, (void **)&dd, &iid, NULL) != DD_OK || !dd) ExitProcess(110);
    if (dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL) != DD_OK) ExitProcess(111);
    if (dd->vtbl->create_surface(dd, &screen, &primary, NULL) != DD_OK || !primary) ExitProcess(112);
    if (dd->vtbl->create_clipper(dd, 0, &clipper, NULL) != DD_OK || !clipper ||
        clipper->vtbl->set_hwnd(clipper, 0, window) != DD_OK ||
        primary->vtbl->set_clipper(primary, clipper) != DD_OK) ExitProcess(113);
    if (dd->vtbl->create_surface(dd, &image, &board, NULL) != DD_OK || !board ||
        dd->vtbl->create_surface(dd, &image, &back, NULL) != DD_OK || !back) ExitProcess(114);
}

void board_present(const DWORD *pixels) {
    /* 主面の座標は画面基準。枠なしの窓は (0, 0) にある。 */
    DDRECT dest = {0, 0, COLS * SCALE, ROWS * SCALE};
    static DWORD previous;
    static BOOL drawn;
    DDCOLORKEY key = {0xff00ff, 0xff00ff};
    BOOL keep_corner = drawn && previous == pixels[0];
    if (!drawn && board->vtbl->set_color_key(board, DDCKEY_SRCBLT, &key) != DD_OK) ExitProcess(119);
    DDSURFACEDESC2 locked;
    locked.size = sizeof locked;
    if (board->vtbl->lock(board, NULL, &locked, DDLOCK_WAIT | DDLOCK_WRITEONLY, NULL) != DD_OK) ExitProcess(115);
    if (!locked.surface || locked.width != COLS || locked.height != ROWS ||
        locked.pitch < (LONG)(COLS * sizeof(DWORD)) || locked.format.bit_count != 32) ExitProcess(116);
    for (int y = 0; y < ROWS; y++) {
        DWORD *row = (DWORD *)((BYTE *)locked.surface + y * locked.pitch);
        for (int x = 0; x < COLS; x++) row[x] = pixels[y * COLS + x];
        /* 前回と同じ隅のマスだけを透かす。キーを無視すれば紫が残り画像照合が失敗する。 */
        if (!y && keep_corner) row[0] = 0xff00ff;
    }
    if (board->vtbl->unlock(board, NULL) != DD_OK) ExitProcess(117);
    DWORD flags = DDBLT_WAIT | (keep_corner ? DDBLT_KEYSRC : 0);
    if (back->vtbl->blt(back, NULL, board, NULL, flags, NULL) != DD_OK) ExitProcess(105);
    if (primary->vtbl->blt(primary, &dest, back, NULL, DDBLT_WAIT, NULL) != DD_OK) ExitProcess(118);
    previous = pixels[0];
    drawn = 1;
}

void board_close(void) {
    DWORD refs = board->vtbl->release(board);
    refs |= back->vtbl->release(back);
    refs |= primary->vtbl->release(primary);
    refs |= clipper->vtbl->release(clipper);
    refs |= dd->vtbl->release(dd);
    if (refs) ExitProcess(119);
}
