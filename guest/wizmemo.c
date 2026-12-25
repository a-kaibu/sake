/*
 * 見える複数行の入力欄の縦断シナリオ。体験版 c02c の Inno Setup は、入れる前の確かめのページに、EDIT を元にした読むだけの複数行の欄を
 * 縦と横のスクロールバー付きで作り、空の文字・書体・上限を整えてから、行の数と位置を尋ねて字を差し込み (VCL の TMemoStrings.Add)、
 * 大きさを変え、ページを見せて SetFocus し、「次へ」の名前を替えてからフォーカスを「次へ」に移す。
 * 挿入点は点滅するので、フォーカスのある間の画素は DestroyCaret の後に書く。資源は guest/wizmemo.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizmemo"
#define WIZARD_PARTS_ONLY
#define WATCHED 9
#define EM_REPLACESEL 0x00C2u
#define EXTRA_PLAIN(msg) ((msg) == EM_REPLACESEL)
#define EXTRA_DC(dc, box) put_spots(dc, (const long *)(box))
/* 親か自分の描く DC (名前つきのフォントを選んでいないもの) の、切り取りの中の点。 */
static void put_spots(void *dc, const long *box);
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"
#include "scrollinfo.h"

IMPORT BOOL WINAPI DestroyCaret(void);
IMPORT BOOL WINAPI PtVisible(HANDLE dc, int x, int y);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

#define EM_GETLINECOUNT 0x00BAu
#define EM_LINEINDEX 0x00BBu
#define EM_LINELENGTH 0x00C1u
#define EM_LINEFROMCHAR 0x00C9u
#define EM_GETFIRSTVISIBLELINE 0x00CEu
#define WM_NCHITTEST 0x0084u
/* WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL | WS_TABSTOP | ES_READONLY | ES_AUTOHSCROLL | ES_AUTOVSCROLL | ES_MULTILINE */
#define WS_MEMO 0x443108C4u

/* 「インストール先:」と、字下げしたフォルダ。 */
static const char TEXT[] = "\x83\x43\x83\x93\x83\x58\x83\x67\x81\x5b\x83\x8b\x90\xe6:\r\n      C:\\Program Files (x86)\\SAKE \x8c\xa9\x96{\x82\xcc\x83\x74\x83\x48\x83\x8b\x83_\r\n";

static HWND memo;

/* 箱の大きさが見えているメモと同じ DC の、縁・クライアント・棒・角の点が切り取りの中か。 */
static void put_spots(void *dc, const long *box) {
    static const short AT[][2] = {{0, 0}, {1, 1}, {2, 2}, {3, 3}, {100, 100}, {467, 50}, {468, 50}, {484, 50}, {485, 50}, {486, 50}, {100, 157}, {100, 158}, {100, 172}, {475, 165}, {100, 174}, {100, 175}, {485, 175}};
    int i;
    if (box[2] - box[0] != 487 || box[3] - box[1] != 177) {
        return;
    }
    put(" spots=");
    for (i = 0; i < 17; i++) {
        put(PtVisible(dc, box[0] + AT[i][0], box[1] + AT[i][1]) ? "1" : "0");
    }
}

static LRESULT ask(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(memo, msg, wparam, lparam);
    call_end(name, (DWORD)result);
    return result;
}

static void bar(const char *name, int which) {
    SCROLLINFO info = {28, 0x17, 0, 0, 0, 0, 0};
    BOOL found;
    SetLastError(MARK);
    found = GetScrollInfo(memo, which, &info);
    put(name);
    put_value("=", (DWORD)found);
    put_value(" min", (DWORD)info.min);
    put_value(" max", (DWORD)info.max);
    put_value(" page", info.page);
    put_value(" pos", (DWORD)info.pos);
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 欄の様式・字の長さ・選び・余白・書式の長方形・行の数と頭と長さ・字の位置・スクロールバー。 */
static void facts(const char *name) {
    static const WPARAM AT[] = {0, 5, 17, 25, 70};
    RECT rect = {0, 0, 0, 0};
    int saved = logging;
    int i;
    logging = 0;
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(memo, -16));
    put_value(" length", (DWORD)SendMessageA(memo, WM_GETTEXTLENGTH, 0, 0));
    put_value(" sel", (DWORD)SendMessageA(memo, EM_GETSEL, 0, 0));
    put_value(" limit", (DWORD)SendMessageA(memo, EM_GETLIMITTEXT, 0, 0));
    put_value(" modified", (DWORD)SendMessageA(memo, EM_GETMODIFY, 0, 0));
    put_value(" margins", (DWORD)SendMessageA(memo, EM_GETMARGINS, 0, 0));
    SendMessageA(memo, EM_GETRECT, 0, (LPARAM)&rect);
    put_rect(" format", &rect);
    put_value(" top", (DWORD)SendMessageA(memo, EM_GETFIRSTVISIBLELINE, 0, 0));
    GetClientRect(memo, &rect);
    put_rect(" client", &rect);
    put("\r\n");
    put_value("lines", (DWORD)SendMessageA(memo, EM_GETLINECOUNT, 0, 0));
    for (i = -1; i < 4; i++) {
        put_value(" index", (DWORD)SendMessageA(memo, EM_LINEINDEX, (WPARAM)i, 0));
    }
    put("\r\n");
    for (i = 0; i < 5; i++) {
        put_value("at", (DWORD)AT[i]);
        put_value(" line", (DWORD)SendMessageA(memo, EM_LINEFROMCHAR, AT[i], 0));
        put_value(" length", (DWORD)SendMessageA(memo, EM_LINELENGTH, AT[i], 0));
        put_value(" pos", (DWORD)SendMessageA(memo, EM_POSFROMCHAR, AT[i], 0));
        put("\r\n");
    }
    bar("horizontal", 0);
    bar("vertical", 1);
    logging = saved;
}

/* VCL の TMemoStrings が一行を足す呼び方。 */
static void add_line(const char *text) {
    DWORD first = 0x55;
    DWORD last = 0x66;
    DWORD count = (DWORD)ask("count", EM_GETLINECOUNT, 0, 0);
    DWORD start = (DWORD)ask("last.index", EM_LINEINDEX, count - 1, 0);
    ask("last.length", EM_LINELENGTH, start, 0);
    ask("select", EM_SETSEL, start, (LPARAM)start);
    ask("replace", EM_REPLACESEL, 0, (LPARAM)text);
    /* スタックの番地を渡すので、手続きの記録は書かない。 */
    logging = 0;
    ask("selected", EM_GETSEL, (WPARAM)&first, (LPARAM)&last);
    logging = 1;
    put_value("first", first);
    put_value(" last", last);
    put("\r\n");
}

static void place(const char *name, HWND hwnd, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(hwnd, NULL, x, y, cx, cy, flags));
}

void entry(void) {
    HWND form;
    HWND inner;
    HWND page;
    HBRUSH white;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    form = open_wizard(&inner);
    white = page_brush;
    select_on_focus = 0;
    logging = 1;
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 46, 66, 487, 219, inner);
    memo = window("memo", 5, "SakeField", 0x200, WS_MEMO, "", 0, 22, 487, 189, page);
    facts("made");
    ask("text.null", WM_SETTEXT, 0, 0);
    ask("setfont", WM_SETFONT, (WPARAM)small, 1);
    facts("fonted");
    ask("setfont.again", WM_SETFONT, (WPARAM)small, 1);
    ask("limit", EM_LIMITTEXT, 0, 0);
    ask("modify", EM_SETMODIFY, 0, 0);
    reveal(memo);
    ask("text.empty", WM_SETTEXT, 0, (LPARAM)"");
    facts("empty");
    add_line(TEXT);
    facts("filled");
    ask("start", EM_SETSEL, 0, 0);
    ask("start.count", EM_GETLINECOUNT, 0, 0);
    place("move", memo, 0, 34, 487, 177, 0x14);
    facts("moved");
    reveal(page);
    focus("focus.memo", memo, next);
    caret("caret.memo");
    ask("app", 0xB029u, 0, 0);
    call_begin("rename");
    call_end("rename", (DWORD)SendMessageA(next, WM_SETTEXT, 0, (LPARAM)"\x83\x43\x83\x93\x83\x58\x83\x67\x81\x5b\x83\x8b(&I)"));
    deliver();
    state("drained");
    caret("caret.drained");
    put_value("destroyed", (DWORD)DestroyCaret());
    put("\r\n");
    quiet_wait();
    facts("shown");
    picture("memo", form, 44, 98, 491, 181);
    /* COLOR_HIGHLIGHT とボタンの色の近さは Windows の配色で違うので、ボタンの絵では名前を使わない。 */
    highlight = 0xFF000000u;
    picture("button", form, 362, 302, 97, 21);
    call_begin("rename.quiet");
    call_end("rename.quiet", (DWORD)SendMessageA(next, WM_SETTEXT, 0, (LPARAM)"&Next >"));
    deliver();
    ask("dlgcode", WM_GETDLGCODE, 0, 0);
    ask("keyup", WM_KEYUP, 13, (LPARAM)0xC01C0001u);
    GetWindowRect(memo, &rect);
    ask("hit.client", WM_NCHITTEST, 0, (LPARAM)((rect.top + 40) << 16 | (rect.left + 40)));
    ask("hit.vertical", WM_NCHITTEST, 0, (LPARAM)((rect.top + 40) << 16 | (rect.right - 10)));
    ask("hit.corner", WM_NCHITTEST, 0, (LPARAM)((rect.bottom - 10) << 16 | (rect.right - 10)));
    focus("focus.next", next, memo);
    deliver();
    quiet_wait();
    picture("left", form, 44, 98, 491, 181);
    /* 体験版の順: フォーカスを得てすぐ失ってから、一度だけ描く。 */
    focus("quick.in", memo, next);
    focus("quick.out", next, memo);
    deliver();
    picture("quick", form, 44, 98, 491, 181);
    /* VCL の読むだけの欄は、COLOR_BTNFACE のブラシを答える。 */
    page_brush = face_brush;
    focus("focus.face", memo, next);
    deliver();
    caret("caret.face");
    DestroyCaret();
    quiet_wait();
    picture("face.focus", form, 44, 98, 491, 181);
    focus("leave.face", next, memo);
    deliver();
    quiet_wait();
    picture("face.left", form, 44, 98, 491, 181);
    page_brush = white;
    /* 全てを選んだ欄。 */
    select_on_focus = 1;
    focus("focus.all", memo, next);
    deliver();
    caret("caret.all");
    DestroyCaret();
    quiet_wait();
    name_highlight();
    picture("all", form, 44, 98, 491, 181);
    focus("leave.all", next, memo);
    deliver();
    quiet_wait();
    picture("all.left", form, 44, 98, 491, 181);
    place("hide", page, 0, 0, 0, 0, 0x97);
    deliver();
    facts("hidden");
    ask("text.last", WM_SETTEXT, 0, (LPARAM)"");
    facts("emptied");
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(memo));
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
