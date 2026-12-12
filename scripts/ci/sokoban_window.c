/* 原本の getchar の境界で盤面を提示し、Win32 のメッセージを経由して一手返す。
 * 他のアプリケーションにキーを送らない。音は各面で次へ進むときの確認音。 */
#include "paint.h"
#include "input.h"
#include "winmm.h"
#include "crt.h"

IMPORT int WINAPI StretchDIBits(HDC, int, int, int, int, int, int, int, int, const void *, const void *, UINT, DWORD);

static int next_key(void);
#define getchar next_key
#include "sokoban.c"
#undef getchar

enum { COLS = 12, ROWS = 10, SCALE = 8 };
static HWND window;

static void present(void) {
    static BITMAPINFOHEADER info = {sizeof(BITMAPINFOHEADER), COLS, -ROWS, 1, 32, BI_RGB};
    static DWORD pixels[ROWS][COLS];
    if (level_rows > ROWS || level_cols > COLS) ExitProcess(92);
    for (int r = 0; r < ROWS; r++) {
        for (int c = 0; c < COLS; c++) {
            char cell = ' ';
            if (r < level_rows && c < level_cols)
                cell = objects[r][c] == ' ' ? base[r][c] : objects[r][c];
            switch (cell) {
                case '#': pixels[r][c] = 0x597383; break;
                case '.': pixels[r][c] = 0x6cdbc5; break;
                case 'B': pixels[r][c] = 0xf0aa54; break;
                case '@': pixels[r][c] = 0xfff5dc; break;
                default: pixels[r][c] = 0x152333; break;
            }
        }
    }
    HDC dc = GetDC(window);
    if (!dc || StretchDIBits(dc, 0, 0, COLS*SCALE, ROWS*SCALE, 0, 0, COLS, ROWS,
                             pixels, &info, DIB_RGB_COLORS, SRCCOPY) != ROWS ||
        !ReleaseDC(window, dc)) ExitProcess(93);
}

static void chime(void) {
    static short pcm[400];
    static WAVEFORMATEX format = {WAVE_FORMAT_PCM, 1, 8000, 16000, 2, 16, 0};
    static WAVEHDR header;
    HWAVEOUT wave;
    HANDLE done = CreateEventA(NULL, 0, 0, NULL);
    for (int i = 0; i < 400; i++) pcm[i] = (i & 8) ? -2048 : 2048;
    header.data = (char *)pcm;
    header.buffer_length = sizeof(pcm);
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

static int next_key(void) {
    present();
    int key = getchar();
    if (key == EOF) ExitProcess(97);
    UINT vk = key == ' ' ? key : key - 'a' + 'A';
    if (!PostMessageA(window, WM_KEYDOWN, vk, 1) ||
        !PostMessageA(window, WM_KEYUP, vk, (LPARAM)0xc0000001)) ExitProcess(98);
    MSG msg;
    while (GetMessageA(&msg, window, WM_KEYFIRST, WM_KEYLAST) > 0) {
        if (msg.message == WM_CHAR) {
            if (msg.wparam != (UINT)key) ExitProcess(99);
            if (key == ' ') chime();
            return msg.wparam;
        }
        if (!TranslateMessage(&msg)) ExitProcess(100);
    }
    ExitProcess(101);
    return EOF;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    return DefWindowProcA(hwnd, msg, w, l);
}

void entry(void) {
    static WNDCLASSA wc;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeBoard";
    if (!RegisterClassA(&wc)) ExitProcess(102);
    window = CreateWindowExA(0, wc.class_name, "Sokoban", WS_POPUP, 0, 0, COLS*SCALE,
                             ROWS*SCALE, NULL, NULL, wc.instance, NULL);
    if (!window) ExitProcess(103);
    ShowWindow(window, 5);
    if (!freopen("moves.txt", "rb", stdin)) ExitProcess(90);
    int result = main();
    if (fflush(stdout)) ExitProcess(91);
    if (!DestroyWindow(window) || !UnregisterClassA(wc.class_name, wc.instance)) ExitProcess(104);
    ExitProcess(result);
}
