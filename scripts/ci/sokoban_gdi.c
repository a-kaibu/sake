/* 通常のウィンドウ版は GDI で盤面を拡大し、waveOut で確認音を鳴らす。 */
#include "sokoban_board.h"
#include "paint.h"
#include "winmm.h"

IMPORT int WINAPI StretchDIBits(HDC, int, int, int, int, int, int, int, int, const void *, const void *, UINT, DWORD);

static HWND board;

void board_open(HWND window) {
    board = window;
}

void board_present(const DWORD *pixels) {
    static BITMAPINFOHEADER info = {sizeof(BITMAPINFOHEADER), COLS, -ROWS, 1, 32, BI_RGB};
    HDC dc = GetDC(board);
    if (!dc || StretchDIBits(dc, 0, 0, COLS*SCALE, ROWS*SCALE, 0, 0, COLS, ROWS,
                             pixels, &info, DIB_RGB_COLORS, SRCCOPY) != ROWS ||
        !ReleaseDC(board, dc)) ExitProcess(93);
}

void board_close(void) {
    board = NULL;
}

void board_chime(HWND window, const short *pcm) {
    static WAVEFORMATEX format = {WAVE_FORMAT_PCM, 1, 8000, 16000, 2, 16, 0};
    static WAVEHDR header;
    HWAVEOUT wave;
    HANDLE done = CreateEventA(NULL, 0, 0, NULL);
    (void)window;
    header.data = (char *)pcm;
    header.buffer_length = SAMPLES * sizeof(short);
    header.flags = 0;
    if (!done || waveOutOpen(&wave, WAVE_MAPPER, &format, (DWORD_PTR)done, 0, CALLBACK_EVENT) ||
        waveOutPrepareHeader(wave, &header, sizeof(header)) ||
        waveOutWrite(wave, &header, sizeof(header))) ExitProcess(94);
    /* 開いた通知も同じイベントに来る。完了をヘッダでも確かめる。 */
    while (!(header.flags & WHDR_DONE))
        if (WaitForSingleObject(done, 2000) != 0) ExitProcess(95);
    if (waveOutUnprepareHeader(wave, &header, sizeof(header)) ||
        waveOutClose(wave) || !CloseHandle(done)) ExitProcess(96);
}
