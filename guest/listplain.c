/*
 * ダイアログのテンプレートの普通の一覧 (LISTBOX、所有者描画でない) の、作成・メッセージ・描画・マウスとキーの操作を問うゲスト。
 *
 * 様式は 16bit の Castle of the Winds の「Learn Spell」の一覧と同じ (WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_GROUP |
 * WS_TABSTOP | LBS_NOTIFY)。タイマーのたびに一段ずつ進め、親に届く知らせ、一覧の答えと画素を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WORD;
typedef HANDLE HDC;
typedef BOOL(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetFocus(void);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

static HWND dialog;
static HWND list;
static int step;

/* 命令の数を抑えるため、画面を書くのは段の範囲ごとに三つのゲスト (listplain・listplain2・listplain3) に分ける。操作はどれも全て行う。 */
#ifndef FIRST_STEP
#define FIRST_STEP 0
#define END_STEP 3
#endif

static void number(int value) {
    put_hex((DWORD)value);
}

static void rect(const char *name, const RECT *r) {
    put(name);
    put(" ");
    number(r->left);
    put(",");
    number(r->top);
    put(",");
    number(r->right);
    put(",");
    number(r->bottom);
    put("\r\n");
}

/* 一覧へ送り、戻り値と最後のエラー (7 を置いてから) を書く。 */
static LRESULT ask(const char *name, UINT message, WPARAM wparam, LPARAM lparam) {
    LRESULT answer;
    DWORD error;
    SetLastError(7);
    answer = SendMessageA(list, message, wparam, lparam);
    error = GetLastError();
    put("  ");
    put(name);
    put(" ");
    put_hex((DWORD)wparam);
    put(" = ");
    put_hex((DWORD)answer);
    put(" error ");
    put_hex(error);
    put("\r\n");
    return answer;
}

static void state(void) {
    RECT r;
    int top;
    ask("getcount", 0x018bu, 0, 0);
    ask("getcursel", 0x0188u, 0, 0);
    top = (int)ask("gettopindex", 0x018eu, 0, 0);
    ask("getitemheight", 0x01a1u, 0, 0);
    GetClientRect(list, &r);
    rect("  client", &r);
    put("  style ");
    put_hex((DWORD)GetWindowLongA(list, -16));
    put(" ex ");
    put_hex((DWORD)GetWindowLongA(list, -20));
    put(GetFocus() == list ? " focused" : " unfocused");
    put("\r\n");
    /* UI の状態 (点線と下線を隠すか) は一覧と親で問う。 */
    put("  uistate list ");
    put_hex((DWORD)SendMessageA(list, 0x0129u, 0, 0));
    put(" dialog ");
    put_hex((DWORD)SendMessageA(GetParent(list), 0x0129u, 0, 0));
    put("\r\n");
    r.left = r.top = r.right = r.bottom = 0;
    ask("getitemrect", 0x0198u, (WPARAM)top, (LPARAM)&r);
    rect("  item", &r);
}

/* 一覧の窓全体の画素を、行ごとに「色の文字と続く数」で書く。 */
static void picture(void) {
    RECT client;
    HDC inside;
    static const int INDICES[] = {5, 8, 13, 14, 15, 16, 20, 0};
    static const char LETTERS[] = "wtHhfsLb";
    RECT r;
    HDC dc;
    int x, y, width, height;
    DWORD colors[8];
    DWORD others[10];
    int found = 0;
    int i;
    if (step < FIRST_STEP || step >= END_STEP) {
        return;
    }
    for (i = 0; i < 8; i++) {
        colors[i] = GetSysColor(INDICES[i]);
    }
    /* 子の GetWindowDC を使わず、クライアントは一覧の DC、外 (枠と棒) は親の DC で読む。 */
    GetClientRect(list, &client);
    MapWindowPoints(list, dialog, (POINT *)&client, 2);
    GetWindowRect(list, &r);
    MapWindowPoints(NULL, dialog, (POINT *)&r, 2);
    width = r.right - r.left;
    height = r.bottom - r.top;
    dc = GetDC(dialog);
    inside = GetDC(list);
    for (y = 0; y < height; y++) {
        char last = 0;
        int run = 0;
        /* 同じ色の続きは引き直さない (命令の数を抑える)。 */
        DWORD seen = 0xffffffffu;
        char seen_letter = 0;
        put("  ");
        for (x = 0; x <= width; x++) {
            char letter = 0;
            if (x < width) {
                int px = r.left + x;
                int py = r.top + y;
                int in = px >= client.left && px < client.right && py >= client.top && py < client.bottom;
                DWORD color = in ? GetPixel(inside, px - client.left, py - client.top) : GetPixel(dc, px, py);
                letter = color == seen ? seen_letter : '?';
                for (i = 0; letter == '?' && i < 8; i++) {
                    if (colors[i] == color) {
                        letter = LETTERS[i];
                    }
                }
                if (letter == '?') {
                    for (i = 0; i < found && others[i] != color; i++) {
                    }
                    if (i == found && found < 10) {
                        others[found++] = color;
                    }
                    if (i < found) {
                        letter = (char)('A' + i);
                    }
                }
                seen = color;
                seen_letter = letter;
            }
            if (letter != last && run != 0) {
                char text[8];
                int at = 7;
                text[at] = 0;
                text[--at] = last;
                do {
                    text[--at] = (char)('0' + run % 10);
                    run /= 10;
                } while (run != 0);
                put(text + at);
            }
            last = letter;
            run++;
        }
        put("\r\n");
    }
    for (i = 0; i < found; i++) {
        put("  color ");
        put_hex((DWORD)('A' + i));
        put("=");
        put_hex(others[i]);
        put("\r\n");
    }
    ReleaseDC(list, inside);
    ReleaseDC(dialog, dc);
}

static void key(DWORD vk, LPARAM lparam) {
    PostMessageA(list, 0x0100u, vk, lparam);
    PostMessageA(list, 0x0101u, vk, lparam | (LPARAM)0xc0000000u);
}

static void click(UINT down, int y) {
    LPARAM at = (LPARAM)((y << 16) | 20);
    PostMessageA(list, down, 1, at);
    PostMessageA(list, 0x0202u, 0, at);
}

static const char *const SPELLS[] = {"Light", "Magic Arrow", "Heal Minor Wounds", "Detect Objects", "Phase Door", "Shield"};
static const char *const MORE[] = {"Clairvoyance", "Sleep Monster", "Teleport", "Identify", "Levitation", "Neutralize Poison"};

static void add(const char *text) {
    ask("addstring", 0x0180u, 0, (LPARAM)text);
}

static void text_of(int index) {
    char value[64];
    int i;
    for (i = 0; i < 64; i++) {
        value[i] = 0;
    }
    ask("gettextlen", 0x018au, (WPARAM)index, 0);
    ask("gettext", 0x0189u, (WPARAM)index, (LPARAM)value);
    put("  text ");
    put(value);
    put("\r\n");
}

static void advance(void) {
    int i;
    put("step ");
    put_hex((DWORD)step);
    put("\r\n");
    switch (step) {
    case 0:
        state();
        picture();
        for (i = 0; i < 6; i++) {
            add(SPELLS[i]);
        }
        state();
        break;
    case 1:
        picture();
        ask("setcursel", 0x0186u, 1, 0);
        ask("setcursel", 0x0186u, 99, 0);
        ask("getcursel", 0x0188u, 0, 0);
        ask("setcursel", 0x0186u, 1, 0);
        ask("setcursel", 0x0186u, (WPARAM)-1, 0);
        ask("getcursel", 0x0188u, 0, 0);
        ask("setcursel", 0x0186u, 1, 0);
        text_of(1);
        text_of(99);
        text_of(-1);
        ask("setitemdata", 0x019au, 1, 1234);
        ask("getitemdata", 0x0199u, 1, 0);
        ask("getitemdata", 0x0199u, 0, 0);
        ask("getitemdata", 0x0199u, 99, 0);
        ask("setitemdata", 0x019au, 99, 1);
        break;
    case 2:
        picture();
        click(0x0201u, 40);
        break;
    case 3:
        state();
        click(0x0201u, 40);
        break;
    case 4:
        click(0x0203u, 56);
        break;
    case 5:
        state();
        picture();
        key(0x28, 0x01500001);
        break;
    case 6:
        state();
        key(0x26, 0x01480001);
        break;
    case 7:
        state();
        key(0x23, 0x014f0001);
        break;
    case 8:
        state();
        key(0x24, 0x01470001);
        break;
    case 9:
        state();
        PostMessageA(list, 0x0102u, 'p', 0x00190001);
        break;
    case 10:
        state();
        key(0x0d, 0x001c0001);
        break;
    case 11:
        state();
        /* 末尾でさらに下、当たる項目の無い字、項目の無い所のクリック。 */
        key(0x23, 0x014f0001);
        break;
    case 12:
        state();
        key(0x28, 0x01500001);
        break;
    case 13:
        state();
        PostMessageA(list, 0x0102u, 'z', 0x002c0001);
        break;
    case 14:
        state();
        click(0x0201u, 150);
        break;
    case 15:
        state();
        for (i = 0; i < 6; i++) {
            add(MORE[i]);
        }
        state();
        break;
    case 16:
        picture();
        ask("setcursel", 0x0186u, 11, 0);
        state();
        break;
    case 17:
        picture();
        ask("setcursel", 0x0186u, 0, 0);
        state();
        key(0x22, 0x01510001);
        break;
    case 18:
        state();
        ask("deletestring", 0x0182u, 0, 0);
        ask("deletestring", 0x0182u, 99, 0);
        ask("insertstring", 0x0181u, 0, (LPARAM) "First");
        ask("insertstring", 0x0181u, (WPARAM)-1, (LPARAM) "Last");
        ask("insertstring", 0x0181u, 99, (LPARAM) "Far");
        state();
        break;
    case 19:
        picture();
        ask("resetcontent", 0x0184u, 0, 0);
        state();
        break;
    case 20:
        picture();
        /* 一文字の項目を続けて足して、どこで最後のエラーが 0 になるかを見る。 */
        for (i = 0; i < 40; i++) {
            add("x");
        }
        ask("resetcontent", 0x0184u, 0, 0);
        for (i = 0; i < 4; i++) {
            add("a long string which needs more room than the others do");
        }
        /* データの有る項目と無い項目の削除で、親に WM_DELETEITEM が届くか。 */
        /* 選んだ項目とその前の項目を足し引きしたときの選び。 */
        ask("setcursel", 0x0186u, 2, 0);
        ask("insertstring", 0x0181u, 0, (LPARAM) "before");
        ask("getcursel", 0x0188u, 0, 0);
        ask("deletestring", 0x0182u, 0, 0);
        ask("getcursel", 0x0188u, 0, 0);
        ask("deletestring", 0x0182u, 2, 0);
        ask("getcursel", 0x0188u, 0, 0);
        ask("setitemdata", 0x019au, 1, 55);
        ask("deletestring", 0x0182u, 0, 0);
        ask("deletestring", 0x0182u, 0, 0);
        ask("deletestring", 0x0182u, 0, 0);
        ask("resetcontent", 0x0184u, 0, 0);
        break;
    case 21:
        EndDialog(dialog, 7);
        break;
    default:
        break;
    }
    step++;
}

static BOOL CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x0110u) {
        dialog = hwnd;
        list = GetDlgItem(hwnd, 100);
        put("init\r\n");
        SetTimer(hwnd, 1, 200, NULL);
        return TRUE;
    }
    if (message == 0x0113u) {
        advance();
        return TRUE;
    }
    if (message == 0x0111u) {
        put("command ");
        put_hex((DWORD)wparam);
        put((HWND)lparam == list ? " list" : " other");
        put("\r\n");
        if ((wparam & 0xffff) == 2) {
            EndDialog(hwnd, 2);
        }
        return TRUE;
    }
    if (message == 0x002bu || message == 0x002cu || message == 0x002du || message == 0x002eu || message == 0x002fu) {
        put("parent ");
        put_hex(message);
        put("\r\n");
    }
    return FALSE;
}

/* 「Learn Spell」と同じ並びの、題名のある箱に一覧と OK のボタン。 */
_Alignas(4) static WORD box[] = {
    0x0000, 0x80c8, 0, 0, 2, 47, 15, 140, 136, 0, 0, 'L', 0, 0,
    0x0001, 0x50a3, 0, 0, 6, 14, 128, 97, 100, 0xffff, 0x0083, 0, 0, 0,
    0x0001, 0x5001, 0, 0, 22, 116, 38, 14, 1, 0xffff, 0x0080, 0, 0, 0,
};

void entry(void) {
    LRESULT result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listplain: start\r\n");
    result = DialogBoxIndirectParamA(GetModuleHandleA(NULL), box, NULL, proc, 0);
    line("answered", (DWORD)result);
    put("listplain: end\r\n");
    ExitProcess(42);
}
