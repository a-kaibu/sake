/* 原本の getchar の境界で盤面を提示し、Win32 のメッセージを経由して一手返す。
 * 他のアプリケーションにキーを送らない。音は各面で次へ進むときの確認音。 */
#include "sokoban_board.h"
#include "input.h"
#include "crt.h"

static int next_key(void);
#define getchar next_key
#include "sokoban.c"
#undef getchar

static HWND window;

static void present(void) {
    static DWORD pixels[ROWS * COLS];
    if (level_rows > ROWS || level_cols > COLS) ExitProcess(92);
    for (int r = 0; r < ROWS; r++) {
        for (int c = 0; c < COLS; c++) {
            char cell = ' ';
            if (r < level_rows && c < level_cols)
                cell = objects[r][c] == ' ' ? base[r][c] : objects[r][c];
            int index = r * COLS + c;
            switch (cell) {
                case '#': pixels[index] = 0x597383; break;
                case '.': pixels[index] = 0x6cdbc5; break;
                case 'B': pixels[index] = 0xf0aa54; break;
                case '@': pixels[index] = 0xfff5dc; break;
                default: pixels[index] = 0x152333; break;
            }
        }
    }
    board_present(pixels);
}

static void chime(void) {
    static short pcm[SAMPLES];
    for (int i = 0; i < SAMPLES; i++) pcm[i] = (i & 8) ? -2048 : 2048;
    board_chime(window, pcm);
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
    board_open(window);
    if (!freopen("moves.txt", "rb", stdin)) ExitProcess(90);
    int result = main();
    if (fflush(stdout)) ExitProcess(91);
    board_close();
    if (!DestroyWindow(window) || !UnregisterClassA(wc.class_name, wc.instance)) ExitProcess(104);
    ExitProcess(result);
}
