/*
 * エージェントの試験のアプリ (`sake agent` のタブ): 見出しが三つのタブのあるウィンドウ。見出しを選ぶと、選んだ位置を書いて終わる。
 *
 * 人 (かエージェント) の操作を待つので、Windows 実機の golden は持たない。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "sakedlg.h"

IMPORT void WINAPI InitCommonControls(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

#define WS_CHILD 0x40000000u
#define TCM_GETCURSEL 0x130Bu
#define TCM_INSERTITEMA 0x1307u
#define TCN_SELCHANGE 0xFFFFFDD9u

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    const char *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEM;

typedef struct {
    HWND from;
    UINT id;
    UINT code;
} Notify;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x004Eu) {
        const Notify *notify = (const Notify *)lparam;
        if (notify->code == TCN_SELCHANGE) {
            line("selected", (DWORD)SendMessageA(notify->from, TCM_GETCURSEL, 0, 0));
            PostQuitMessage(0);
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    static const char *const names[] = {"General", "Ab", "Advanced"};
    WNDCLASSA wc = {0};
    DWORD fonts = 0;
    HGDIOBJ font;
    HWND parent;
    HWND tab;
    MSG msg;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitCommonControls();
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeAgentTab";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeAgentTab", "tabs", 0x00CF0000u, 0, 0, 260, 140, NULL, NULL, wc.instance, NULL);
    tab = CreateWindowExA(0, "SysTabControl32", "", WS_CHILD, 0, 0, 240, 80, parent, (HMENU)7, wc.instance, NULL);
    SendMessageA(tab, 0x0030u, (WPARAM)font, 0);
    for (i = 0; i < 3; i++) {
        TCITEM item = {0};
        item.mask = 1;
        item.text = names[i];
        SendMessageA(tab, TCM_INSERTITEMA, (WPARAM)i, (LPARAM)&item);
    }
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    ShowWindow(tab, 5);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    ExitProcess(42);
}
