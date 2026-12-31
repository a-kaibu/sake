/*
 * 画面に出した ToolbarWindow32 の絵を問うゲスト。ボタンの組み方は guest/toolbarpaint.h と同じ。緑のクラスのブラシを持つ見える親の
 * 下に帯を作り、隠してボタンを足してから見せ、仕切り線の非クライアントも含む帯の範囲の画素を親の DC からをメモリの DC へ写して、
 * 行ごとに (色:数) の並びで書く。guest/toolbarshow.c は版 5.82、guest/toolbarshow6.c は版 6 の manifest を持つ。
 */
#include "out.h"
/* toolbarpaint.h の型と画像を使い、場面はここで決める。 */
#define run __attribute__((unused)) toolbarpaint_run
#include "toolbarpaint.h"
#undef run
#include "paint.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ScreenToClient(HWND hwnd, int *point);
IMPORT HWND WINAPI GetParent(HWND hwnd);

IMPORT HWND WINAPI WindowFromDC(HDC dc);
IMPORT BOOL WINAPI GetViewportOrgEx(HDC dc, int *point);
IMPORT DWORD WINAPI GetObjectType(void *object);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, int *point);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);

static HDC canvas_dc;
static HWND watched;
static HBRUSH painted_by_parent;
/* 親が地を塗らずに 0 を返す。 */
static int declines;

/* NMTBCUSTOMDRAW の欄を、書かれない終わりの iListGap を除いて書く。0、4、12、13、14 番はハンドルなので、0 かどうかだけを書く。 */
static void custom_draw(const DWORD *fields) {
    int index;
    for (index = 1; index < 27; index++) {
        if (index == 4 || index == 12 || index == 13 || index == 14) {
            number(" set=", fields[index] != 0);
        } else {
            number(" ", (int)fields[index]);
        }
    }
    number(" from=", fields[0] == (DWORD)watched);
}

/* 帯を描き直す間に親が受けるメッセージを書き、帯の DC の地の塗りは青にして誰が塗ったかを絵に残す。 */
static LRESULT WINAPI parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watched) {
        int origin[2] = {0, 0};
        put(" parent message=");
        put_hex(msg);
        if (msg == 0x0014u || msg == 0x0318u) {
            GetViewportOrgEx((HDC)wparam, origin);
            number(" own=", WindowFromDC((HDC)wparam) == watched);
            number(" type=", (int)GetObjectType((void *)wparam));
            number(" org.x=", origin[0]);
            number(" org.y=", origin[1]);
            GetWindowOrgEx((HDC)wparam, origin);
            number(" window.x=", origin[0]);
            number(" window.y=", origin[1]);
            {
                RECT box;
                GetClipBox((HDC)wparam, &box);
                number(" clip=", box.left);
                number(",", box.top);
                number(",", box.right);
                number(",", box.bottom);
            }
        }
        if (msg == 0x004Eu) {
            custom_draw((const DWORD *)lparam);
        }
        put("\r\n");
        if (msg == 0x0014u && declines) {
            return 0;
        }
        if (msg == 0x0014u) {
            RECT all;
            all.left = -2000;
            all.top = -2000;
            all.right = 2000;
            all.bottom = 2000;
            FillRect((HDC)wparam, &all, painted_by_parent);
            return 1;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void dumped(const char *label) {
    int x;
    int y;
    GdiFlush();
    put(label);
    put(" pixels:\r\n");
    for (y = 0; y < HEIGHT; y++) {
        x = 0;
        while (x < WIDTH) {
            DWORD color = pixels[y * WIDTH + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < WIDTH && (pixels[y * WIDTH + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", count);
            x += count;
        }
        put("\r\n");
    }
}

static void shown(const char *label, HWND bar) {
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    RECT window;
    HDC dc;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas_dc, &all, back);
    DeleteObject(back);
    UpdateWindow(bar);
    GetWindowRect(bar, &window);
    put(label);
    number(" width=", window.right - window.left);
    number(" height=", window.bottom - window.top);
    put("\r\n");
    /* 親は WS_CLIPCHILDREN でないので、親の DC から帯の非クライアントまで読める。 */
    {
        int corner[2] = {window.left, window.top};
        ScreenToClient(GetParent(bar), corner);
        dc = GetDC(GetParent(bar));
        BitBlt(canvas_dc, 0, 0, window.right - window.left, window.bottom - window.top, dc, corner[0], corner[1], 0x00CC0020u);
        ReleaseDC(GetParent(bar), dc);
    }
    dumped(label);
}

/* 帯の DC への WM_ERASEBKGND の答えと、塗られた画素。 */
static void erased(const char *label, HWND bar) {
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas_dc, &all, back);
    DeleteObject(back);
    put(label);
    put(" erase:\r\n");
    number(" answer=", (int)SendMessageW(bar, 0x0014u, (WPARAM)canvas_dc, 0));
    put("\r\n");
    dumped(label);
}

static void on_screen(const char *name, DWORD style, int labels, HGDIOBJ font) {
    static const unsigned short first[] = {'A', 'd', 'd', 0};
    static const unsigned short second[] = {'T', 'e', 's', 't', 0};
    TBBUTTON_ buttons[4];
    HBITMAP images = strip(canvas_dc, 0);
    void *list;
    HWND parent;
    HWND bar;
    int index;

    put("== ");
    put(name);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeBarShow", "parent", 0x00CF0000u, 100, 100, 180, 120, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    bar = CreateWindowExW(0, BAR_CLASS, 0, style, 0, 0, 0, 0, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(bar, 0);
    SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 0);
    SendMessageW(bar, TB_BUTTONSTRUCTSIZE_, sizeof(TBBUTTON_), 0);
    list = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    ImageList_AddMasked(list, images, 0x00FF00FFu);
    SendMessageW(bar, TB_SETIMAGELIST_, 0, (LPARAM)list);
    for (index = 0; index < 4; index++) {
        buttons[index].bitmap = index == 1;
        buttons[index].command = 100 + index;
        buttons[index].state = index == 1 ? 0 : 4; /* 二つ目は無効 */
        buttons[index].style = index == 2;         /* 三つ目は BTNS_SEP */
        buttons[index].reserved[0] = 0;
        buttons[index].reserved[1] = 0;
        buttons[index].data = 0;
        buttons[index].string = labels && index != 2 ? (int)(index == 3 ? second : first) : 0;
    }
    SendMessageW(bar, TB_ADDBUTTONSW_, 4, (LPARAM)buttons);
    SendMessageW(bar, TB_AUTOSIZE_, 0, 0);
    line("style", (DWORD)SendMessageW(bar, 0x439u, 0, 0)); /* TB_GETSTYLE */
    ShowWindow(bar, 5);
    UpdateWindow(parent);
    shown(name, bar);
    put(name);
    put(" repaint:\r\n");
    watched = bar;
    InvalidateRect(bar, NULL, 1);
    shown(name, bar);
    put(name);
    put(" sent:\r\n");
    SendMessageW(bar, WM_PAINT_, (WPARAM)canvas_dc, 0);
    erased(name, bar);
    watched = NULL;
    DestroyWindow(parent);
    DeleteObject(images);
}

#ifdef TOOLBARSHOW_UNUSED
/* guest/rebarshow.h は型と画素の書き出しだけを使う。 */
__attribute__((unused))
#endif
static void toolbarshow_scenes(void) {
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HBITMAP canvas;
    HGDIOBJ font;
    LPVOID bits;
    WNDCLASSA wc = {0};

    InitCommonControls();
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe"); /* CLEARTYPE_QUALITY */
    wc.proc = parent_proc;
    painted_by_parent = CreateSolidBrush(0x00FF0000u);
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeBarShow";
    wc.background = CreateSolidBrush(0x0000FF00u);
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
    on_screen("flat text", 0x50000B00u, 1, font);
    on_screen("flat", 0x50000B00u, 0, font);
    on_screen("nodivider", 0x50000B40u, 0, font);
    on_screen("plain", 0x50000000u, 0, font);
    /* CCS_BOTTOM: 親の上端に無い帯で、親の地の DC の原点が分かる。 */
    on_screen("bottom", 0x50000B03u, 0, font);
    declines = 1;
    on_screen("declined", 0x50000B00u, 0, font);
}
