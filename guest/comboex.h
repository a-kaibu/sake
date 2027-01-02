/*
 * ComboBoxEx32 を 7-Zip File Manager の順 (ツールバーの子として 0x50800042 で作る、CCM_SETUNICODEFORMAT、CBEM_SETIMAGELIST、
 * CBEM_SETEXTENDEDSTYLE、CBEM_GETEDITCONTROL、ReBarWindow32 の帯に入れる) で使い、窓の長方形と様式、中のコンボボックスと Edit、
 * 親への知らせ、項目を問うゲスト。guest/comboex.c は版 5.82、guest/comboex6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT void *WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT ATOM WINAPI RegisterClassW(const void *class_info);
IMPORT HINSTANCE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetClassNameW(HWND hwnd, unsigned short *name, int count);
IMPORT BOOL WINAPI SetWindowTextW(HWND hwnd, const unsigned short *text);
IMPORT int WINAPI GetWindowTextW(HWND hwnd, unsigned short *text, int count);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define RB_SETBARINFO_ 0x404u
#define RB_GETRECT_ 0x409u
#define RB_GETBANDINFOW_ 0x41Cu
#define RB_INSERTBANDW_ 0x40Au
#define RB_GETBARHEIGHT_ 0x41Bu
#define CCM_SETUNICODEFORMAT_ 0x2005u
#define CBEM_SETIMAGELIST_ 0x402u
#define CBEM_GETCOMBOCONTROL_ 0x406u
#define CBEM_GETEDITCONTROL_ 0x407u
#define CBEM_INSERTITEMW_ 0x40Bu
#define CBEM_GETITEMW_ 0x40Du
#define CBEM_SETEXTENDEDSTYLE_ 0x40Eu
#define CB_GETCOUNT_ 0x146u
#define CB_GETCURSEL_ 0x147u
#define CB_RESETCONTENT_ 0x14Bu
#define CB_SETCURSEL_ 0x14Eu
#define CB_GETITEMHEIGHT_ 0x154u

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

typedef struct {
    UINT mask;
    int iItem;
    unsigned short *pszText;
    int cchTextMax;
    int iImage;
    int iSelectedImage;
    int iOverlay;
    int iIndent;
    LPARAM lParam;
} ITEM; /* COMBOBOXEXITEMW */

static const unsigned short PARENT_CLASS[] = {'S', 'a', 'k', 'e', 'C', 'b', 'e', 'x', 0};
static const unsigned short REBAR_CLASS[] = {'R', 'e', 'B', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static const unsigned short BAR_CLASS[] = {'T', 'o', 'o', 'l', 'b', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static const unsigned short EX_CLASS[] = {'C', 'o', 'm', 'b', 'o', 'B', 'o', 'x', 'E', 'x', '3', '2', 0};
static HWND owner;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_wide(const char *name, const unsigned short *text) {
    int index;
    put(name);
    put("=");
    for (index = 0; index < 63 && text[index]; index++) {
        char one[2];
        one[0] = (char)text[index];
        one[1] = 0;
        put(one);
    }
}

/* CBEN_INSERTITEM・CBEN_DELETEITEM・CBEN_GETDISPINFOW の NMCOMBOBOXEXW の項目。 */
static void notified(const DWORD *words) {
    if (words[2] != 0xFFFFFCDFu && words[2] != 0xFFFFFCDEu && words[2] != 0xFFFFFCD9u) {
        return;
    }
    put("  notice");
    put_value(" id", words[1]);
    put_value(" mask", words[3]);
    put_value(" item", words[4]);
    put_value(" pointer", words[5] != 0);
    put_value(" cch", words[6]);
    put_value(" image", words[7]);
    put_value(" selected", words[8]);
    put_value(" overlay", words[9]);
    put_value(" indent", words[10]);
    put_value(" lparam", words[11]);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == 0x4Eu || msg == 0x55u || msg == 0x210u || msg == 0x111u || msg == 0x2Bu || msg == 0x2Cu || msg == 0x2Du)) {
        put("  parent");
        put_value(" msg", msg);
        put_value(" wparam", msg == 0x111u || msg == 0x210u ? (DWORD)wparam : 0);
        put_value(" lparam", msg == 0x55u ? (DWORD)lparam : 0);
        put_value(" code", msg == 0x4Eu ? ((const DWORD *)lparam)[2] : 0);
        put("\r\n");
        if (msg == 0x4Eu) {
            notified((const DWORD *)lparam);
        }
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

/* `window` のクラス、様式、番号、`base` のクライアント座標の長方形、親が `base` か。 */
static void window_of(const char *name, HWND window, HWND base) {
    RECT rect;
    POINT origin;
    unsigned short class_name[64];
    class_name[0] = 0;
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(base, &origin);
    GetWindowRect(window, &rect);
    put(name);
    put_value(" there", window != 0);
    GetClassNameW(window, class_name, 64);
    put_wide(" class", class_name);
    put_value(" style", (DWORD)GetWindowLongW(window, -16));
    put_value(" exstyle", (DWORD)GetWindowLongW(window, -20));
    put_value(" id", (DWORD)GetWindowLongW(window, -12));
    put_value(" left", (DWORD)(rect.left - origin.x));
    put_value(" top", (DWORD)(rect.top - origin.y));
    put_value(" right", (DWORD)(rect.right - origin.x));
    put_value(" bottom", (DWORD)(rect.bottom - origin.y));
    put_value(" child", GetParent(window) == base);
    put("\r\n");
}

static void report(const char *name, HWND ex, HWND parent) {
    HWND combo = (HWND)SendMessageW(ex, CBEM_GETCOMBOCONTROL_, 0, 0);
    HWND edit = (HWND)SendMessageW(ex, CBEM_GETEDITCONTROL_, 0, 0);
    unsigned short text[64];

    put(name);
    put("\r\n");
    window_of(" ex", ex, parent);
    window_of(" combo", combo, ex);
    window_of(" edit", edit, combo);
    put_value(" count", (DWORD)SendMessageW(ex, CB_GETCOUNT_, 0, 0));
    put_value(" cursel", (DWORD)SendMessageW(ex, CB_GETCURSEL_, 0, 0));
    put_value(" itemheight", (DWORD)SendMessageW(ex, CB_GETITEMHEIGHT_, (WPARAM)-1, 0));
    text[0] = 0;
    GetWindowTextW(edit, text, 64);
    put_wide(" edittext", text);
    text[0] = 0;
    GetWindowTextW(ex, text, 64);
    put_wide(" extext", text);
    put("\r\n");
}

static void item(HWND ex, int index) {
    unsigned short text[64];
    ITEM got;
    UINT i;
    for (i = 0; i < sizeof got / 4; i++) {
        ((volatile UINT *)&got)[i] = 0;
    }
    text[0] = 0;
    got.mask = 0x37u; /* TEXT | IMAGE | SELECTEDIMAGE | INDENT | LPARAM */
    got.iItem = index;
    got.pszText = text;
    got.cchTextMax = 64;
    put_value(" getitem", (DWORD)SendMessageW(ex, CBEM_GETITEMW_, 0, (LPARAM)&got));
    put_value(" image", (DWORD)got.iImage);
    put_value(" selected", (DWORD)got.iSelectedImage);
    put_value(" indent", (DWORD)got.iIndent);
    put_value(" lparam", (DWORD)got.lParam);
    put_wide(" text", got.pszText ? got.pszText : text);
    put("\r\n");
}

static void change(HWND ex, const char *name, int index, UINT mask, const unsigned short *text, int image, int indent) {
    ITEM set;
    UINT i;
    for (i = 0; i < sizeof set / 4; i++) {
        ((volatile UINT *)&set)[i] = 0;
    }
    set.mask = mask;
    set.iItem = index;
    set.pszText = (unsigned short *)text;
    set.iImage = image;
    set.iSelectedImage = image;
    set.iIndent = indent;
    set.lParam = 0x2000 + indent;
    put_value(name, (DWORD)SendMessageW(ex, 0x40Cu, 0, (LPARAM)&set));
    put("\r\n");
    report("after", ex, owner);
    item(ex, index);
}

static void add(HWND ex, const unsigned short *text, int image, int indent) {
    ITEM added;
    UINT i;
    for (i = 0; i < sizeof added / 4; i++) {
        ((volatile UINT *)&added)[i] = 0;
    }
    added.mask = 0x37u;
    added.lParam = 0x1000 + indent;
    added.iItem = -1;
    added.pszText = (unsigned short *)text;
    added.iImage = image;
    added.iSelectedImage = image;
    added.iIndent = indent;
    put_value("insertitem", (DWORD)SendMessageW(ex, CBEM_INSERTITEMW_, 0, (LPARAM)&added));
    put("\r\n");
}

/* 親の直の子として作る: 親への知らせを見る。 */
static void direct(void) {
    static const unsigned short ABC[] = {'C', ':', '\\', 0};
    static const unsigned short DEF[] = {'D', 'o', 'c', 's', 0};
    static const unsigned short PATH[] = {'C', ':', '\\', 'D', 'a', 't', 'a', 0};
    HWND ex;
    void *images = ImageList_Create(16, 16, 0x20u, 2, 1);

    put("== direct\r\n");
    logging = 1;
    ex = CreateWindowExW(0, EX_CLASS, 0, 0x50800042u, 0, 0, 100, 620, owner, (HMENU)7, GetModuleHandleW(0), 0);
    report("created", ex, owner);
    put_value("class style", GetClassLongA(ex, -26));
    put_value(" unicode", (DWORD)SendMessageW(ex, CCM_SETUNICODEFORMAT_, 1, 0));
    put_value(" images", (DWORD)SendMessageW(ex, CBEM_SETIMAGELIST_, 0, (LPARAM)images));
    put_value(" extended", (DWORD)SendMessageW(ex, CBEM_SETEXTENDEDSTYLE_, 4, 4));
    put("\r\n");
    report("set", ex, owner);
    add(ex, ABC, 0, 0);
    add(ex, DEF, 1, 1);
    report("items", ex, owner);
    item(ex, 0);
    item(ex, 1);
    item(ex, -1);
    put_value("settext", (DWORD)SetWindowTextW((HWND)SendMessageW(ex, CBEM_GETEDITCONTROL_, 0, 0), PATH));
    put("\r\n");
    report("typed", ex, owner);
    item(ex, -1);
    put_value("setcursel", (DWORD)SendMessageW(ex, CB_SETCURSEL_, 1, 0));
    put("\r\n");
    report("selected", ex, owner);
    item(ex, -1);
    /* 7-Zip File Manager はパスの欄に WM_SETTEXT で文字を置く。 */
    put_value("extext.path", (DWORD)SendMessageW(ex, 0xCu, 0, (LPARAM)PATH));
    put("\r\n");
    report("settext.path", ex, owner);
    item(ex, -1);
    put_value("extext.item", (DWORD)SendMessageW(ex, 0xCu, 0, (LPARAM)DEF));
    put("\r\n");
    report("settext.item", ex, owner);
    put_value("extext.api", (DWORD)SetWindowTextW(ex, ABC));
    put("\r\n");
    report("settext.api", ex, owner);
    put_value("extext.null", (DWORD)SendMessageW(ex, 0xCu, 0, 0));
    put("\r\n");
    report("settext.null", ex, owner);
    /* 7-Zip File Manager はパスの欄の項目 -1 (選びの欄) に CBEM_SETITEMW で画像と文字を置く。 */
    change(ex, "setitem.edit.all", -1, 0x37u, PATH, 1, 2);
    change(ex, "setitem.edit.image", -1, 0x06u, 0, 0, 0);
    change(ex, "setitem.edit.text", -1, 0x01u, DEF, 0, 0);
    put_value("setcursel.after", (DWORD)SendMessageW(ex, CB_SETCURSEL_, 0, 0));
    put("\r\n");
    report("after", ex, owner);
    item(ex, -1);
    change(ex, "setitem.edit.lparam", -1, 0x20u, 0, 0, 4);
    change(ex, "setitem.item", 1, 0x37u, PATH, 0, 3);
    change(ex, "setitem.past", 5, 0x01u, DEF, 0, 0);
    put_value("reset", (DWORD)SendMessageW(ex, CB_RESETCONTENT_, 0, 0));
    put("\r\n");
    report("reset", ex, owner);
    put_value("move", (DWORD)MoveWindow(ex, 10, 2, 300, 0, 1));
    put("\r\n");
    report("moved", ex, owner);
    logging = 0;
    DestroyWindow(ex);
}

/* 新しい欄で、項目 -1 に文字を置く前の CBEM_SETITEMW が Edit の文字をどうするか。 */
static void fresh(void) {
    static const unsigned short PATH[] = {'C', ':', '\\', 'D', 'a', 't', 'a', 0};
    static const unsigned short ABC[] = {'C', ':', '\\', 0};
    HWND ex;
    void *images = ImageList_Create(16, 16, 0x20u, 2, 1);

    put("== fresh\r\n");
    logging = 1;
    ex = CreateWindowExW(0, EX_CLASS, 0, 0x50800042u, 0, 0, 100, 620, owner, (HMENU)9, GetModuleHandleW(0), 0);
    SendMessageW(ex, CCM_SETUNICODEFORMAT_, 1, 0);
    SendMessageW(ex, CBEM_SETIMAGELIST_, 0, (LPARAM)images);
    put_value("wm_settext", (DWORD)SendMessageW(ex, 0xCu, 0, (LPARAM)PATH));
    put("\r\n");
    change(ex, "fresh.image", -1, 0x06u, 0, 1, 0);
    put_value("wm_settext", (DWORD)SendMessageW(ex, 0xCu, 0, (LPARAM)ABC));
    put("\r\n");
    item(ex, -1);
    change(ex, "fresh.image.again", -1, 0x06u, 0, 0, 0);
    add(ex, PATH, 1, 2);
    SendMessageW(ex, CB_SETCURSEL_, 0, 0);
    change(ex, "fresh.after.select", -1, 0x06u, 0, 0, 0);
    change(ex, "fresh.text", -1, 0x01u, ABC, 0, 0);
    SendMessageW(ex, CB_SETCURSEL_, 0, 0);
    change(ex, "fresh.image.kept", -1, 0x06u, 0, 1, 0);
    SendMessageW(ex, 0xCu, 0, (LPARAM)ABC);
    change(ex, "fresh.indent.kept", -1, 0x10u, 0, 0, 5);
    logging = 0;
    DestroyWindow(ex);
}

static void insert(HWND rebar, HWND child, UINT style, UINT cxmin, UINT cymin, UINT cx) {
    BAND band;
    UINT i;
    for (i = 0; i < sizeof band / 4; i++) {
        ((volatile UINT *)&band)[i] = 0;
    }
    band.cbSize = sizeof band;
    band.fMask = 0x71u; /* STYLE | CHILD | CHILDSIZE | SIZE */
    band.fStyle = style;
    band.hwndChild = child;
    band.cxMinChild = cxmin;
    band.cyMinChild = cymin;
    band.cx = cx;
    put_value("insert", (DWORD)SendMessageW(rebar, RB_INSERTBANDW_, (WPARAM)-1, (LPARAM)&band));
    put("\r\n");
}

static void bands(HWND rebar) {
    int index;
    put_value("height", (DWORD)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0));
    put("\r\n");
    for (index = 0; index < 2; index++) {
        RECT rect;
        rect.left = rect.top = rect.right = rect.bottom = 0;
        put_value(" band", (DWORD)SendMessageW(rebar, RB_GETRECT_, (WPARAM)index, (LPARAM)&rect));
        put_value(" left", (DWORD)rect.left);
        put_value(" top", (DWORD)rect.top);
        put_value(" right", (DWORD)rect.right);
        put_value(" bottom", (DWORD)rect.bottom);
        put("\r\n");
    }
}

/* 二つ目の帯の cxMinChild と cx。 */
static void band_info(HWND rebar) {
    BAND band;
    UINT i;
    for (i = 0; i < sizeof band / 4; i++) {
        ((volatile UINT *)&band)[i] = 0;
    }
    band.cbSize = sizeof band;
    band.fMask = 0x871u;
    put_value(" info", (DWORD)SendMessageW(rebar, RB_GETBANDINFOW_, 1, (LPARAM)&band));
    put_value(" cxmin", band.cxMinChild);
    put_value(" cymin", band.cyMinChild);
    put_value(" cx", band.cx);
    put_value(" header", band.cxHeader);
    put("\r\n");
}

/* 7-Zip File Manager のパネル: ReBar の一つ目の帯は小さいツールバー、二つ目はそのツールバーの子として作ったコンボボックス。 */
static void panel(HWND host) {
    static const DWORD info[3] = {12, 0, 0};
    HWND rebar;
    HWND bar;
    HWND ex;
    RECT rect;

    put("== panel\r\n");
    logging = 1;
    rebar = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, host, 0, GetModuleHandleW(0), 0);
    SendMessageW(rebar, RB_SETBARINFO_, 0, (LPARAM)info);
    bar = CreateWindowExW(0, BAR_CLASS, 0, 0x50000944u, 0, 0, 0, 0, rebar, 0, GetModuleHandleW(0), 0);
    ex = CreateWindowExW(0, EX_CLASS, 0, 0x50800042u, 0, 0, 100, 620, bar, (HMENU)8, GetModuleHandleW(0), 0);
    report("in toolbar", ex, bar);
    insert(rebar, bar, 0x100u, 24, 22, 24);
    GetWindowRect(ex, &rect);
    insert(rebar, ex, 0x100u, 30, (UINT)(rect.bottom - rect.top), 1000);
    report("in rebar", ex, rebar);
    bands(rebar);
    band_info(rebar);
    put_value("move", (DWORD)MoveWindow(rebar, 0, 0, 400, (int)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0), 1));
    put("\r\n");
    report("wide", ex, rebar);
    bands(rebar);
    band_info(rebar);
    put_value("move", (DWORD)MoveWindow(rebar, 0, 0, 90, (int)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0), 1));
    put("\r\n");
    report("narrow", ex, rebar);
    bands(rebar);
    band_info(rebar);
    logging = 0;
    DestroyWindow(rebar);
}

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void *WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, void *dc);
IMPORT void *WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI DeleteObject(void *object);
IMPORT DWORD WINAPI SetPixel(void *dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI GetPixel(void *dc, int x, int y);

/* 見える欄に描画のメッセージを送り、答えと親への知らせを書く (7-Zip File Manager のパスの欄は描き直される)。 */
static void painted(const unsigned short *parent_class, HINSTANCE instance) {
    HWND window;
    HWND ex;
    void *dc;
    void *region;

    put("== painted\r\n");
    window = CreateWindowExW(0, parent_class, 0, 0x00CF0000u, 40, 40, 400, 200, 0, 0, instance, 0);
    ex = CreateWindowExW(0, EX_CLASS, 0, 0x50800042u, 0, 0, 100, 620, window, (HMENU)11, instance, 0);
    ShowWindow(window, 5);
    UpdateWindow(window);
    logging = 1;
    put_value("ncpaint.whole", (DWORD)SendMessageW(ex, 0x85u, 1, 0));
    put("\r\n");
    region = CreateRectRgn(0, 0, 20, 10);
    put_value("ncpaint.region", (DWORD)SendMessageW(ex, 0x85u, (WPARAM)region, 0));
    put("\r\n");
    DeleteObject(region);
    dc = GetDC(ex);
    SetPixel(dc, 50, 2, 0x00FF00FFu);
    put_value("erase", (DWORD)SendMessageW(ex, 0x14u, (WPARAM)dc, 0));
    put_value(" pixel", (DWORD)GetPixel(dc, 50, 2));
    put("\r\n");
    ReleaseDC(ex, dc);
    put_value("paint", (DWORD)SendMessageW(ex, 0xFu, 0, 0));
    put("\r\n");
    logging = 0;
    DestroyWindow(window);
}

IMPORT int WINAPI GetObjectW(void *object, int size, void *out);

static void font_of(const char *name, HWND window) {
    struct {
        LONG height, width, escapement, orientation, weight;
        unsigned char flags[8];
        unsigned short face[32];
    } font;
    void *handle = (void *)SendMessageW(window, 0x31u, 0, 0);
    int got;
    put(name);
    put_value(" font", handle != 0);
    font.face[0] = 0;
    font.height = font.weight = 0;
    got = handle ? GetObjectW(handle, sizeof font, &font) : 0;
    put_value(" got", (DWORD)got);
    put_value(" height", (DWORD)font.height);
    put_value(" weight", (DWORD)font.weight);
    put_wide(" face", font.face);
    put("\r\n");
}

/* 作ったばかりの ComboBoxEx32 と中のコンボボックスと Edit の書体と、Edit の余白。 */
static void fonted(HINSTANCE instance, const char *name, DWORD style) {
    HWND window = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 40, 40, 400, 200, 0, 0, instance, 0);
    HWND ex = CreateWindowExW(0, EX_CLASS, 0, style, 0, 0, 200, 200, window, (HMENU)12, instance, 0);
    HWND combo = (HWND)SendMessageW(ex, CBEM_GETCOMBOCONTROL_, 0, 0);
    HWND edit = (HWND)SendMessageW(ex, CBEM_GETEDITCONTROL_, 0, 0);

    put("== fonts ");
    put(name);
    put("\r\n");
    font_of("ex", ex);
    font_of("combo", combo);
    font_of("edit", edit);
    if (edit != 0) {
        put_value("margins", (DWORD)SendMessageW(edit, 0xD4u, 0, 0));
        put("\r\n");
    }
    DestroyWindow(window);
}

static void run(void) {
    static const DWORD controls[2] = {8, 0x604};
    static struct {
        UINT style;
        WNDPROC proc;
        int extra[2];
        HINSTANCE instance;
        void *icon;
        void *cursor;
        void *background;
        const unsigned short *menu;
        const unsigned short *name;
    } window_class;
    HWND host;

    put_value("init", (DWORD)InitCommonControlsEx(controls));
    put("\r\n");
    window_class.proc = proc;
    window_class.instance = GetModuleHandleW(0);
    window_class.name = PARENT_CLASS;
    RegisterClassW(&window_class);
    owner = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 0, 0, 600, 400, 0, 0, window_class.instance, 0);
    direct();
    fresh();
    host = CreateWindowExW(0, PARENT_CLASS, 0, 0x50000000u, 0, 0, 500, 300, owner, 0, window_class.instance, 0);
    panel(host);
    DestroyWindow(owner);
    painted(PARENT_CLASS, window_class.instance);
    fonted(window_class.instance, "dropdown", 0x50800042u);
}
