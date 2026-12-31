/*
 * 画面に出した ReBarWindow32 の絵を問うゲスト。帯の組み方は 7-Zip File Manager と同じ (様式 0x56800649・拡張の様式 0x80、
 * ツールバーの子を持つ帯)。緑のクラスのブラシを持つ見える親の下で描かせ、親が受けるメッセージと帯の受けるメッセージを順に書き、
 * 帯の範囲の画素を親の DC からメモリの DC へ写して、行ごとに (色:数) の並びで書く。guest/rebarshow.c は版 5.82、
 * guest/rebarshow6.c は版 6 の manifest を持つ。
 */
/* toolbarshow.h の型と画像と画素の書き出しを使い、場面と親の手続きはここで決める。 */
#define TOOLBARSHOW_UNUSED
#include "toolbarshow.h"

IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcW(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

typedef struct {
    UINT cbSize;
    UINT fMask;
    UINT fStyle;
    DWORD clrFore;
    DWORD clrBack;
    unsigned short *lpText;
    UINT cch;
    int iImage;
    HWND hwndChild;
    UINT cxMinChild;
    UINT cyMinChild;
    UINT cx;
    void *hbmBack;
    UINT wID;
    UINT cyChild;
    UINT cyMaxChild;
    UINT cyIntegral;
    UINT cxIdeal;
    LPARAM lParam;
    UINT cxHeader;
} BAND; /* 0x50 バイト */

static const unsigned short REBAR_CLASS[] = {'R', 'e', 'B', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static HWND rebar_window;
static HWND bar_windows[2];
static WNDPROC rebar_proc;
static int listening;

/* どの窓か: 1 は帯、2 と 3 はツールバー、0 は他。 */
static int named(HWND window) {
    if (window == rebar_window) {
        return 1;
    }
    if (window == bar_windows[0]) {
        return 2;
    }
    return window == bar_windows[1] ? 3 : 0;
}

/* WM_NOTIFY の知らせ: 送り主と番号、NM_CUSTOMDRAW なら段と矩形。 */
static void notice(const DWORD *words) {
    number(" from=", named((HWND)words[0]));
    number(" code=", (int)words[2]);
    if (words[2] == 0xFFFFFFF4u) {
        number(" stage=", (int)words[3]);
        number(" rect=", (int)words[5]);
        number(",", (int)words[6]);
        number(",", (int)words[7]);
        number(",", (int)words[8]);
        number(" item=", (int)words[9]);
        number(" state=", (int)words[10]);
    }
}

static void device(HDC dc) {
    int origin[2] = {0, 0};
    RECT box;
    number(" of=", named(WindowFromDC(dc)));
    number(" type=", (int)GetObjectType(dc));
    GetViewportOrgEx(dc, origin);
    number(" org=", origin[0]);
    number(",", origin[1]);
    GetWindowOrgEx(dc, origin);
    number(" window=", origin[0]);
    number(",", origin[1]);
    GetClipBox(dc, &box);
    number(" clip=", box.left);
    number(",", box.top);
    number(",", box.right);
    number(",", box.bottom);
}

static void received(const char *label, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(label);
    put_hex(msg);
    if (msg == 0x0014u || msg == 0x0318u) {
        device((HDC)wparam);
    }
    if (msg == 0x000Fu) {
        number(" dc=", wparam != 0);
    }
    if (msg == 0x004Eu) {
        notice((const DWORD *)lparam);
    }
    put("\r\n");
}

static LRESULT WINAPI listened(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT answer;
    if (listening) {
        received(" rebar message=", msg, wparam, lparam);
    }
    answer = CallWindowProcW(rebar_proc, hwnd, msg, wparam, lparam);
    if (listening && (msg == 0x000Fu || msg == 0x0014u || msg == 0x004Eu || msg == 0x0318u)) {
        put(" rebar answered=");
        put_hex(msg);
        number(" value=", (int)answer);
        put("\r\n");
    }
    return answer;
}

static int forwarding;

static LRESULT WINAPI host_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (forwarding && (msg == 0x0111u || msg == 0x004Eu || msg == 0x002Bu || msg == 0x002Cu || msg == 0x007Bu || msg == 0x0020u)) {
        put(" parent message=");
        put_hex(msg);
        number(" wparam=", msg == 0x007Bu || msg == 0x0020u ? named((HWND)wparam) : (int)wparam);
        number(" lparam=", msg == 0x0111u ? named((HWND)lparam) : 0);
        if (msg == 0x004Eu) {
            const DWORD *words = (const DWORD *)lparam;
            number(" from=", named((HWND)words[0]));
            number(" code=", (int)words[2]);
            if (words[2] == 0xFFFFFFF2u || words[2] == 0xFFFFFFFBu || words[2] == 0xFFFFFFFEu) { /* NM_NCHITTEST、NM_RCLICK、NM_CLICK */
                number(" item=", (int)words[3]);
                number(" x=", (int)words[5]);
                number(" y=", (int)words[6]);
                number(" hit=", (int)words[7]);
            }
        }
        put("\r\n");
        return forwarding == 2 ? 0 : 77;
    }
    if (listening) {
        received(" parent message=", msg, wparam, lparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void seen(const char *label) {
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    RECT window;
    HWND parent = GetParent(rebar_window);
    int corner[2];
    HDC dc;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas_dc, &all, back);
    DeleteObject(back);
    UpdateWindow(parent);
    GetWindowRect(rebar_window, &window);
    put(label);
    number(" width=", window.right - window.left);
    number(" height=", window.bottom - window.top);
    put("\r\n");
    corner[0] = window.left;
    corner[1] = window.top;
    ScreenToClient(parent, corner);
    /* 親は WS_CLIPCHILDREN でないので、親の DC から帯と子まで読める。 */
    dc = GetDC(parent);
    BitBlt(canvas_dc, 0, 0, window.right - window.left, window.bottom - window.top, dc, corner[0], corner[1], 0x00CC0020u);
    ReleaseDC(parent, dc);
    dumped(label);
}

/* ツールバーの様式は 7-Zip の 0x50000944 に WS_CLIPSIBLINGS と WS_CLIPCHILDREN を足す。 */
static HWND tools(int count, void *list) {
    TBBUTTON_ button = {0};
    HWND bar = CreateWindowExW(0, BAR_CLASS, 0, 0x46000944u, 0, 0, 0, 0, rebar_window, 0, GetModuleHandleA(NULL), NULL);
    int index;
    SendMessageW(bar, TB_BUTTONSTRUCTSIZE_, sizeof button, 0);
    SendMessageW(bar, TB_SETIMAGELIST_, 0, (LPARAM)list);
    button.state = 4;
    for (index = 0; index < count; index++) {
        button.bitmap = index & 1;
        button.command = 100 + index;
        SendMessageW(bar, TB_ADDBUTTONSW_, 1, (LPARAM)&button);
    }
    return bar;
}

static void band(HWND child) {
    BAND info;
    RECT size;
    UINT at;
    for (at = 0; at < sizeof info / 4; at++) {
        ((volatile UINT *)&info)[at] = 0;
    }
    SendMessageW(child, 0x453u, 0, (LPARAM)&size); /* TB_GETMAXSIZE */
    info.cbSize = sizeof info;
    info.fMask = 0x71u; /* STYLE | CHILD | CHILDSIZE | SIZE */
    info.fStyle = 0x100u; /* RBBS_NOGRIPPER */
    info.hwndChild = child;
    info.cxMinChild = (UINT)size.left;
    info.cyMinChild = (UINT)size.top;
    info.cx = (UINT)size.left;
    line("insert", (DWORD)SendMessageW(rebar_window, 0x40Au, (WPARAM)-1, (LPARAM)&info)); /* RB_INSERTBANDW */
}

static void arranged(const char *name, int count, const int *buttons) {
    static const DWORD barinfo[3] = {12, 0, 0};
    HBITMAP images = strip(canvas_dc, 0);
    void *list = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    HWND parent;
    int index;

    put("== ");
    put(name);
    put("\r\n");
    ImageList_AddMasked(list, images, 0x00FF00FFu);
    parent = CreateWindowExA(0, "SakeRebarShow", "parent", 0x00CF0000u, 100, 100, 180, 140, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    rebar_window = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, parent, NULL, GetModuleHandleA(NULL), NULL);
    bar_windows[0] = bar_windows[1] = 0;
    rebar_proc = (WNDPROC)SetWindowLongW(rebar_window, -4, (LONG)listened);
    SendMessageW(rebar_window, 0x404u, 0, (LPARAM)barinfo); /* RB_SETBARINFO */
    /* 幅は帯を足す前に決める (高さは帯が自分で変える)。 */
    SetWindowPos(rebar_window, NULL, 0, 0, 160, 0, 0x14u);
    for (index = 0; index < count; index++) {
        bar_windows[index] = tools(buttons[index], list);
        band(bar_windows[index]);
    }
    for (index = 0; index < count; index++) {
        ShowWindow(bar_windows[index], 5);
    }
    /* 帯を組む間の描画を済ませる: 親の描き直しの要り方と消去を送る時は user32 が決めるので、ここでは帯の描き直しを書く。 */
    UpdateWindow(parent);
    listening = 1;
    put(name);
    put(" shown:\r\n");
    seen(name);
    put(name);
    put(" repaint:\r\n");
    InvalidateRect(rebar_window, NULL, 1);
    seen(name);
    put(name);
    put(" kept:\r\n");
    InvalidateRect(rebar_window, NULL, 0);
    seen(name);
    listening = 0;
    DestroyWindow(parent);
    DeleteObject(images);
}

/* 帯に送ったメッセージの答え。 */
static void sent(const char *label, UINT msg, WPARAM wparam, LPARAM lparam);

/* カーソルを替えてから WM_SETCURSOR を送り、答えと、矢印になったかを書く。 */
static void cursored(const char *label, HWND to, HWND over, LPARAM lparam) {
    SetCursor(LoadCursorA(NULL, (LPCSTR)32514)); /* IDC_WAIT */
    put(label);
    number(" answer=", (int)SendMessageW(to, 0x0020u, (WPARAM)over, lparam));
    put("\r\n");
    line(" arrow", (DWORD)(GetCursor() == LoadCursorA(NULL, (LPCSTR)32512)));
    line(" wait", (DWORD)(GetCursor() == LoadCursorA(NULL, (LPCSTR)32514)));
}

/* 帯に送ったメッセージの答え。 */
static void sent(const char *label, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT answer = SendMessageW(rebar_window, msg, wparam, lparam);
    put(label);
    number(" answer=", (int)answer);
    put("\r\n");
}

/* 子の知らせを親へ中継するか、帯の上の点と操作にどう答えるか。 */
/* 帯のクライアントの点 (x, y) への WM_NCHITTEST。 */
static void pointed(int x, int y) {
    int corner[2] = {0, 0};
    ScreenToClient(rebar_window, corner);
    number("at x=", x);
    number(" y=", y);
    sent("", 0x0084u, 0, (LPARAM)(((y - corner[1]) << 16) | ((x - corner[0]) & 0xFFFF)));
}

/* 行と帯の境の点の当たり判定。buttons は帯ごとのツールバーのボタンの数。 */
static void edges(const char *name, const int *buttons) {
    static const int down[10] = {-2, -1, 0, 21, 22, 23, 24, 45, 46, 47};
    static const int across[13] = {-1, 0, 1, 2, 44, 45, 46, 47, 48, 49, 50, 159, 160};
    static const DWORD barinfo[3] = {12, 0, 0};
    void *list = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    HWND parent;
    int index;

    put("== edges ");
    put(name);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeRebarShow", "parent", 0x00CF0000u, 100, 100, 180, 140, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    rebar_window = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, parent, NULL, GetModuleHandleA(NULL), NULL);
    bar_windows[0] = bar_windows[1] = 0;
    SendMessageW(rebar_window, 0x404u, 0, (LPARAM)barinfo); /* RB_SETBARINFO */
    SetWindowPos(rebar_window, NULL, 0, 0, 160, 0, 0x14u);
    for (index = 0; index < 2; index++) {
        bar_windows[index] = tools(buttons[index], list);
        band(bar_windows[index]);
    }
    for (index = 0; index < 2; index++) {
        ShowWindow(bar_windows[index], 5);
    }
    UpdateWindow(parent);
    line("rows", (DWORD)SendMessageW(rebar_window, 0x40Du, 0, 0)); /* RB_GETROWCOUNT */
    forwarding = 2;
    for (index = 0; index < 10; index++) {
        pointed(10, down[index]);
    }
    for (index = 0; index < 13; index++) {
        pointed(across[index], 10);
    }
    forwarding = 0;
    DestroyWindow(parent);
}

/* ツールバーと、親の様式に手を加えない子 (DefWindowProcA) の WM_SETCURSOR。 */
static void cursors(HWND parent) {
    WNDCLASSA wc = {0};
    HWND plain;
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeRebarPlain";
    RegisterClassA(&wc);
    plain = CreateWindowExA(0, "SakeRebarPlain", "plain", 0x40000000u, 0, 60, 10, 10, parent, NULL, GetModuleHandleA(NULL), NULL);
    cursored("toolbar cursor", bar_windows[0], bar_windows[0], 0x02000001);
    cursored("plain cursor", plain, plain, 0x02000001);
    DestroyWindow(plain);
}

static void asked_around(void) {
    static const int points[5][2] = {{1, 1}, {10, 10}, {150, 10}, {10, 24}, {150, 40}};
    DWORD header[12] = {0};
    RECT window;
    HWND parent;
    int count[2] = {3, 4};
    void *list = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    int index;

    put("== around\r\n");
    parent = CreateWindowExA(0, "SakeRebarShow", "parent", 0x00CF0000u, 100, 100, 180, 140, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    rebar_window = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, parent, NULL, GetModuleHandleA(NULL), NULL);
    bar_windows[0] = bar_windows[1] = 0;
    /* 幅は帯を足す前に決める (高さは帯が自分で変える)。 */
    SetWindowPos(rebar_window, NULL, 0, 0, 160, 0, 0x14u);
    for (index = 0; index < 2; index++) {
        bar_windows[index] = tools(count[index], list);
        band(bar_windows[index]);
    }
    for (index = 0; index < 2; index++) {
        ShowWindow(bar_windows[index], 5);
    }
    UpdateWindow(parent);
    forwarding = 1;
    sent("command", 0x0111u, 100, (LPARAM)bar_windows[0]);
    header[0] = (DWORD)bar_windows[0];
    header[2] = 0x1234u;
    sent("notify", 0x004Eu, 0, (LPARAM)header);
    header[2] = 0xFFFFFFF4u;
    header[3] = 1;
    sent("customdraw", 0x004Eu, 0, (LPARAM)header);
    sent("drawitem", 0x002Bu, 5, 0);
    GetWindowRect(rebar_window, &window);
    for (index = 0; index < 5; index++) {
        LPARAM point = (LPARAM)(((window.top + points[index][1]) << 16) | ((window.left + points[index][0]) & 0xFFFF));
        sent("hit", 0x0084u, 0, point);
    }
    cursored("cursor", rebar_window, rebar_window, 0x02000001);
    cursored("cursor child", rebar_window, bar_windows[0], 0x02000001);
    cursored("cursor border", rebar_window, rebar_window, 0x02000012);
    sent("move", 0x0200u, 0, 0x000A0096);
    sent("down", 0x0201u, 1, 0x000A0096);
    sent("up", 0x0202u, 0, 0x000A0096);
    sent("double", 0x0203u, 1, 0x000A0096);
    sent("right", 0x0205u, 0, 0x000A0096);
    cursors(parent);
    forwarding = 2;
    put("-- answering zero\r\n");
    cursors(parent);
    for (index = 0; index < 5; index++) {
        LPARAM point = (LPARAM)(((window.top + points[index][1]) << 16) | ((window.left + points[index][0]) & 0xFFFF));
        sent("hit", 0x0084u, 0, point);
    }
    cursored("cursor", rebar_window, rebar_window, 0x02000001);
    cursored("cursor child", rebar_window, bar_windows[0], 0x02000001);
    cursored("cursor border", rebar_window, rebar_window, 0x02000012);
    sent("down", 0x0201u, 1, 0x000A0096);
    sent("up", 0x0202u, 0, 0x000A0096);
    sent("rdown", 0x0204u, 2, 0x000A0096);
    sent("right", 0x0205u, 0, 0x000A0096);
    sent("measureitem", 0x002Cu, 5, 0);
    sent("context", 0x007Bu, (WPARAM)rebar_window, 0x000A0096);
    forwarding = 0;
    DestroyWindow(parent);
}

static void arranged_all(void) {
    static const DWORD controls[2] = {8, 0x404};
    static const int one[1] = {3};
    static const int two[2] = {3, 4};
    BITMAPINFOHEADER header = {0};
    HBITMAP canvas;
    LPVOID bits;
    WNDCLASSA wc = {0};

    InitCommonControlsEx(controls);
    wc.proc = host_proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.background = CreateSolidBrush(0x0000FF00u);
    wc.class_name = "SakeRebarShow";
    RegisterClassA(&wc);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    canvas_dc = CreateCompatibleDC(NULL);
    canvas = CreateDIBSection(canvas_dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(canvas_dc, canvas);
    arranged("empty", 0, one);
    arranged("one", 1, one);
    arranged("two", 2, two);
    asked_around();
    {
        static const int rows[2] = {3, 4};
        static const int row[2] = {2, 2};
        edges("rows", rows);
        edges("row", row);
    }
}
