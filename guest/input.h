/* input のゲストが使う user32 の入力の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_INPUT_H
#define SAKE_GUEST_INPUT_H

#include "user.h"

typedef unsigned short WORD;
typedef short SHORT;

typedef struct {
    LONG dx;
    LONG dy;
    DWORD mouse_data;
    DWORD flags;
    DWORD time;
    DWORD extra;
} MOUSEINPUT;

typedef struct {
    WORD vk;
    WORD scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD pad[2];
} KEYBDINPUT;

typedef struct {
    DWORD type;
    union {
        MOUSEINPUT mi;
        KEYBDINPUT ki;
    } u;
} INPUT;

#define INPUT_MOUSE 0u
#define INPUT_KEYBOARD 1u
#define KEYEVENTF_EXTENDEDKEY 0x0001u
#define KEYEVENTF_KEYUP 0x0002u
#define KEYEVENTF_UNICODE 0x0004u
#define MOUSEEVENTF_LEFTDOWN 0x0002u
#define MOUSEEVENTF_LEFTUP 0x0004u
#define MOUSEEVENTF_RIGHTDOWN 0x0008u
#define MOUSEEVENTF_RIGHTUP 0x0010u
#define MOUSEEVENTF_WHEEL 0x0800u

#define SW_SHOW 5
#define WM_SETFOCUS 0x0007u
#define WM_KILLFOCUS 0x0008u
#define WM_KEYFIRST 0x0100u
#define WM_KEYDOWN 0x0100u
#define WM_KEYUP 0x0101u
#define WM_CHAR 0x0102u
#define WM_SYSKEYDOWN 0x0104u
#define WM_SYSKEYUP 0x0105u
#define WM_SYSCHAR 0x0106u
#define WM_KEYLAST 0x0109u
#define WM_MOUSEFIRST 0x0200u
#define WM_MOUSEMOVE 0x0200u
#define WM_LBUTTONDOWN 0x0201u
#define WM_LBUTTONUP 0x0202u
#define WM_RBUTTONDOWN 0x0204u
#define WM_RBUTTONUP 0x0205u
#define WM_MOUSEWHEEL 0x020Au
#define WM_MOUSELAST 0x020Eu

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);
IMPORT UINT WINAPI SendInput(UINT count, INPUT *inputs, int size);
IMPORT SHORT WINAPI GetKeyState(int vk);
IMPORT SHORT WINAPI GetAsyncKeyState(int vk);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);

#endif
