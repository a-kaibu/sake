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
    UINT_PTR extra; /* x64 の Windows は INPUT の大きさを 40 バイトでしか受けない。 */
} MOUSEINPUT;

typedef struct {
    WORD vk;
    WORD scan;
    DWORD flags;
    DWORD time;
    UINT_PTR extra; /* x64 の Windows は INPUT の大きさを 40 バイトでしか受けない。 */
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

typedef struct {
    HWND hwnd;
    HWND insert_after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

#define SW_SHOWNORMAL 1
#define SW_SHOW 5
#define WS_VISIBLE 0x10000000u
#define CS_DBLCLKS 0x0008u
#define WM_ACTIVATE 0x0006u
#define WM_PAINT 0x000Fu
#define WM_ERASEBKGND 0x0014u
#define WM_SHOWWINDOW 0x0018u
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_MOUSEACTIVATE 0x0021u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_CONTEXTMENU 0x007Bu
#define WM_GETICON 0x007Fu
#define WM_NCHITTEST 0x0084u
#define WM_NCPAINT 0x0085u
#define WM_NCACTIVATE 0x0086u
#define WM_IME_SETCONTEXT 0x0281u
#define WM_IME_NOTIFY 0x0282u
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

/* このプロセスが最後の入力を受けたことにする (どのウィンドウにも意味の無い Shift の押しと離し)。Windows 実機
 * (CI) は、前の実行のプロセスが最後の入力を受けていると SetForegroundWindow を拒み (0)、見せたウィンドウも
 * 前面にならずにポインタが届かない。送った入力の数を返す。 */
static inline UINT take_last_input(void) {
    static INPUT inputs[2];
    UINT i;
    for (i = 0; i < 2; i++) {
        inputs[i].type = INPUT_KEYBOARD;
        inputs[i].u.ki.vk = 0x10;
        inputs[i].u.ki.scan = 0;
        inputs[i].u.ki.flags = i == 0 ? 0 : KEYEVENTF_KEYUP;
        inputs[i].u.ki.time = 0;
        inputs[i].u.ki.extra = 0;
    }
    return SendInput(2, inputs, sizeof(INPUT));
}

/* 最後の入力をキーボードに戻して終わる (Shift の切り替えの状態を変えないように二度)。Windows 実機は、最後の入力が
 * マウスだとダイアログの下線とフォーカスの枠を隠し、WM_UPDATEUISTATE を送る。マウスの入力を送ったまま終わると、
 * 後に動く測定 (guest/dlgowner.c) の答えが変わる。 */
static inline void leave_keyboard_last(void) {
    take_last_input();
    take_last_input();
}

#endif
