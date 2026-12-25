/* 同じ盤面と確認音を GDI・waveOut と DirectDraw・DirectSound に渡す。 */
#ifndef SOKOBAN_BOARD_H
#define SOKOBAN_BOARD_H

#include "user.h"

enum { COLS = 12, ROWS = 10, SCALE = 8, SAMPLES = 400 };

void board_open(HWND window);
void board_present(const DWORD *pixels);
void board_chime(HWND window, const short *pcm);
void board_close(void);

#endif
