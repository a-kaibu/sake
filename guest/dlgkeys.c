/*
 * モーダルのダイアログの輪 (user32 の DialogBoxIndirectParamA) が、投函されたキーをどう扱うかを問うゲスト。
 *
 * 一行の Edit と二つの押しボタンのダイアログを作り、タイマーのたびに一つのキーをフォーカスのコントロールへ投函する。コントロールと
 * ダイアログに届くキーのメッセージ、フォーカスの移り、WM_COMMAND、Edit の文字を書く。最後の Escape で閉じる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WORD;
typedef BOOL(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int count);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

static HWND dialog;
static void *old_proc[3];
static int step;

static void number(DWORD value) {
    char text[12];
    int at = 11;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(text + at);
}

static void name(HWND hwnd) {
    if (hwnd == dialog) {
        put("dlg");
    } else if (hwnd == NULL) {
        put("null");
    } else {
        put("c");
        number((DWORD)GetDlgCtrlID(hwnd));
    }
}

/* キー・フォーカス・BM_SETSTYLE のメッセージ。WM_GETDLGCODE は lParam の MSG の宛先と番号と wParam も書く。 */
static void note(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message != 0x0007u && message != 0x0008u && message != 0x0087u && message != 0x00f4u && !(message >= 0x0100u && message <= 0x0102u)) {
        return;
    }
    put("  to ");
    name(hwnd);
    put(" ");
    put_hex(message);
    if (message == 0x0007u || message == 0x0008u) {
        put(" ");
        name((HWND)wparam);
    } else {
        put(" ");
        put_hex((DWORD)wparam);
    }
    if (message == 0x0087u && lparam != 0) {
        const MSG *msg = (const MSG *)lparam;
        put(" msg ");
        name(msg->hwnd);
        put(" ");
        put_hex(msg->message);
        put(" ");
        put_hex((DWORD)msg->wparam);
        put(" ");
        put_hex((DWORD)msg->lparam);
    } else if (message >= 0x0100u && message <= 0x0102u) {
        put(" ");
        put_hex((DWORD)lparam);
    }
    put("\r\n");
}

static LRESULT CALLBACK watch(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    int id = GetDlgCtrlID(hwnd);
    note(hwnd, message, wparam, lparam);
    return CallWindowProcA(old_proc[id == 100 ? 0 : id], hwnd, message, wparam, lparam);
}

/* 投函するキー。押し (vk と lParam) と、離すかどうか。 */
static const struct {
    DWORD vk;
    LPARAM lparam;
    int released;
} KEYS_SENT[] = {
    {'A', 0x001e0001, 1},  {'B', 0x00300001, 1},  {0x08, 0x000e0001, 1}, {0x0d, 0x001c0001, 1},
    {0x09, 0x000f0001, 1}, {0x27, 0x014d0001, 1}, {0x20, 0x00390001, 1}, {0x25, 0x014b0001, 1},
    {0x0d, 0x001c0001, 1}, {0x1b, 0x00010001, 0},
};

static void text(void) {
    char value[16];
    GetWindowTextA(GetDlgItem(dialog, 100), value, sizeof value);
    put("  text ");
    put(value);
    put("\r\n");
}

static BOOL CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x0110u) {
        dialog = hwnd;
        SetTimer(hwnd, 1, 30, NULL);
        return TRUE;
    }
    if (message == 0x0113u) {
        HWND focus = GetFocus();
        DWORD vk;
        /* 見せ終えた後から書く (最初のフォーカスの置き方は問わない)。 */
        if (old_proc[0] == NULL) {
            static const int ids[] = {100, 1, 2};
            int i;
            for (i = 0; i < 3; i++) {
                old_proc[ids[i] == 100 ? 0 : ids[i]] = (void *)SetWindowLongA(GetDlgItem(hwnd, ids[i]), -4, (LONG)watch);
            }
        }
        if (step >= (int)(sizeof KEYS_SENT / sizeof KEYS_SENT[0])) {
            return TRUE;
        }
        vk = KEYS_SENT[step].vk;
        text();
        put("key ");
        put_hex(vk);
        put(" at ");
        name(focus);
        put("\r\n");
        PostMessageA(focus, 0x0100u, vk, KEYS_SENT[step].lparam);
        if (KEYS_SENT[step].released) {
            PostMessageA(focus, 0x0101u, vk, KEYS_SENT[step].lparam | (LPARAM)0xc0000000u);
        }
        step++;
        return TRUE;
    }
    if (message == 0x0111u) {
        put("command ");
        put_hex((DWORD)wparam);
        put(" ");
        name((HWND)lparam);
        put("\r\n");
        if ((wparam & 0xffff) == 2) {
            EndDialog(hwnd, 7);
        }
        return TRUE;
    }
    if (message == 0x0400u) {
        put("getdefid\r\n");
    }
    return FALSE;
}

/* 項目は { 様式, 拡張の様式 0, x, y, cx, cy, id, 0xffff, クラス, 文字, 追加 0 }。 */
#define ITEM(style, y, id, class_) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, 4, y, 60, 14, id, 0xffff, class_, 'x', 0, 0
/* 文字の無い項目 (末尾の一語で次の項目を 4 バイトの境界にそろえる)。 */
#define BARE(style, y, id, class_) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, 4, y, 60, 14, id, 0xffff, class_, 0, 0, 0

/* システムの書体 (DS_SETFONT の無い) の DS_MODALFRAME の箱に、Edit と二つの押しボタン。 */
_Alignas(4) static WORD box[] = {
    0x0080, 0x80c8, 0, 0, 3, 0, 0, 120, 70, 0, 0, 0,
    BARE(0x50810080u, 4, 100, 0x81), ITEM(0x50010001u, 24, 1, 0x80), ITEM(0x50010000u, 44, 2, 0x80),
};

void entry(void) {
    LRESULT result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgkeys: start\r\n");
    result = DialogBoxIndirectParamA(GetModuleHandleA(NULL), box, NULL, proc, 0);
    put("answered ");
    number((DWORD)result);
    put("\r\ndlgkeys: end\r\n");
    ExitProcess(42);
}
