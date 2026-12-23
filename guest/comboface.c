/*
 * コンボボックスの開くボタンの絵 (user32)。下向きの三角の位置と大きさがコンボボックスの高さで決まるので、書体の大きさの違う
 * 見えるモーダルのダイアログを順に出し、使えるものと使えないものの、右端のボタンの画素を読む (体験版 4907 の起動メニューの
 * コンボボックスは高さ 21)。
 *
 * combo の行は番号・幅・高さ。続く行はボタンの一行ずつで、色を一字で書く (前の行と同じなら =)。
 */
#include "out.h"
#include "user.h"
#include "input.h"
#include "gdi.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define WM_INITDIALOG 0x0110u
#define DIALOGS 15
/* ボタンの幅 (SM_CXVSCROLL の 17) と縁の 2。 */
#define BUTTON 19
#define MOST_HIGH 64

static void draw(HWND dialog, int id) {
    BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    DWORD *bits = NULL;
    HWND box = GetDlgItem(dialog, id);
    HDC screen = GetDC(box);
    HDC memory = CreateCompatibleDC(screen);
    HBITMAP bitmap;
    HGDIOBJ was;
    RECT client;
    DWORD x;
    int y;
    GetClientRect(box, &client);
    put("combo ");
    put_hex((DWORD)id);
    put(" ");
    put_hex((DWORD)client.right);
    put(",");
    put_hex((DWORD)client.bottom);
    put("\r\n");
    for (x = 0; x < sizeof info; x++) {
        raw[x] = 0;
    }
    *(DWORD *)&raw[0] = 40;
    *(LONG *)&raw[4] = BUTTON;
    *(LONG *)&raw[8] = -MOST_HIGH;
    *(DWORD *)&raw[12] = 1u | 32u << 16;
    bitmap = CreateDIBSection(memory, &info, 0, (LPVOID *)&bits, NULL, 0);
    was = SelectObject(memory, bitmap);
    BitBlt(memory, 0, 0, BUTTON, (int)client.bottom, screen, (int)client.right - BUTTON, 0, 0x00CC0020u);
    GdiFlush();
    for (y = 0; y < client.bottom && y < MOST_HIGH; y++) {
        const DWORD *row = bits + y * BUTTON;
        char text[BUTTON + 1];
        int same = y != 0;
        for (x = 0; x < BUTTON; x++) {
            DWORD color = row[x] & 0xFFFFFFu;
            same &= y != 0 && color == (row[(int)x - BUTTON] & 0xFFFFFFu);
            text[x] = color == 0xF0F0F0u ? '.' : color == 0 ? '#' : color == 0xFFFFFFu ? 'W' : color == 0xE3E3E3u ? 'l' : color == 0xA0A0A0u ? 's' : color == 0x696969u ? 'd' : '?';
        }
        text[BUTTON] = 0;
        put(same ? "=" : text);
        put("\r\n");
    }
    SelectObject(memory, was);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(box, screen);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    (void)lparam;
    if (msg == WM_INITDIALOG) {
        /* 体験版と同じに、WM_INITDIALOG の中で動かす (隠れたまま活性になる)。 */
        SetWindowPos(hwnd, NULL, 100, 50, 0, 0, 0x0001u);
        SetTimer(hwnd, 1, 200, NULL);
        return 1;
    }
    if (msg == WM_TIMER) {
        KillTimer(hwnd, 1);
        draw(hwnd, 1);
        draw(hwnd, 2);
        EndDialog(hwnd, 7);
        return 1;
    }
    return 0;
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comboface: start\r\n");
    GetSystemMetrics(0);
    SetCursorPos(5, 5);
    take_last_input();
    for (i = 1; i <= DIALOGS; i++) {
        line("dialog", (DWORD)i);
        line("end", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), (LPCSTR)(DWORD)i, NULL, proc, 0));
    }
    put("comboface: end\r\n");
    ExitProcess(42);
}
