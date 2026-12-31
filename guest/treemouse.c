/*
 * SysTreeView32 がマウスと縦の送りで何をするかを問うゲスト。隠れた親の木にボタンの上げを投函してから押しを送り、親が受ける知らせと、
 * 後の選び、最初に見える項目、開きを書く。
 */
#include "treeprobe.h"

IMPORT HWND WINAPI GetCapture(void);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT DWORD WINAPI GetMessagePos(void);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI GetKeyboardState(unsigned char *state);
IMPORT BOOL WINAPI SetKeyboardState(unsigned char *state);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

/* 親が知らせに返す答え (NM_CLICK・NM_DBLCLK・NM_RCLICK)。 */
static LRESULT clicked;

/* 直前に押した点 (木のクライアント)。 */
static POINT pressed;

static LPARAM screen(POINT at) {
    ClientToScreen(tree, &at);
    return (LPARAM)(((DWORD)(at.y & 0xFFFF) << 16) | (DWORD)(at.x & 0xFFFF));
}

/* 0 でなければ TVN_KEYDOWN の戻り値を 1 にする。 */
static BOOL answered;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == WM_NOTIFY) {
        const Notify *notify = (const Notify *)lparam;
        DWORD code = notify->code;
        put("  notify");
        field("code", code);
        if (code == 0xFFFFFE6Fu || code == 0xFFFFFE6Eu || code == 0xFFFFFE6Bu || code == 0xFFFFFE6Au || code == 0xFFFFFE69u || code == 0xFFFFFE68u) {
            const DWORD *words = (const DWORD *)(notify + 1);
            field("action", words[0]);
            field("x", words[21]);
            field("y", words[22]);
        }
        field("capture", (DWORD)(GetCapture() == tree));
        /* NM_RCLICK の間の落とし先。 */
        if (code == 0xFFFFFFFBu) {
            logging = FALSE;
            field("drop", number(next(8u, NULL)));
            logging = TRUE;
        }
        /* TVN_BEGINDRAGA と TVN_BEGINRDRAGA の itemNew。 */
        if (code == 0xFFFFFE69u || code == 0xFFFFFE68u) {
            const DWORD *words = (const DWORD *)(notify + 1);
            field("mask", words[11]);
            field("item", number((HANDLE)words[12]));
            field("state", words[13]);
            field("lparam", words[20]);
        }
        put("\r\n");
        if (code == 0xFFFFFE64u && answered) {
            return 1;
        }
        if (code == 0xFFFFFFFEu || code == 0xFFFFFFFDu || code == 0xFFFFFFFBu) {
            return clicked;
        }
        return 0;
    }
    if (logging && msg != 0x0020u) {
        put("  parent");
        field("msg", msg);
        if (msg == 0x0127u) {
            field("wparam", (DWORD)wparam);
            field("lparam", (DWORD)lparam);
        }
        if (msg == 0x007Bu) {
            field("self", (DWORD)((HWND)wparam == tree));
            field("cursor", (DWORD)((DWORD)lparam == GetMessagePos()));
            field("point", (DWORD)(lparam == screen(pressed)));
        }
        put("\r\n");
    }
    /* 既定の手続きの WM_CONTEXTMENU は、点が見出しの上ならシステムメニューを開いて待つ。 */
    if (msg == 0x007Bu) {
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void shown(void) {
    BOOL was = logging;
    int at;
    logging = FALSE;
    put("  caret");
    put_hex(number(next(9u, NULL)));
    field("top", number(next(5u, NULL)));
    field("drop", number(next(8u, NULL)));
    put(" states");
    for (at = 1; at <= 8; at++) {
        put(" ");
        put_hex((DWORD)SendMessageA(tree, TVM_GETITEMSTATE, (WPARAM)items[at], 0xFFFF));
    }
    field("capture", (DWORD)(GetCapture() == tree));
    put("\r\n");
    logging = was;
}

static void open(HWND parent, DWORD style) {
    logging = FALSE;
    create(parent, style, 150, 80);
    fill();
}

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static LPARAM point(int x, int y) {
    return (LPARAM)(((DWORD)(y & 0xFFFF) << 16) | (DWORD)(x & 0xFFFF));
}

static void report(DWORD answer) {
    MSG msg;
    line("  answer", answer);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        /* 残るかを問うのはマウスのメッセージ (WM_MOUSEFIRST から WM_MOUSELAST) だけ。 */
        if (msg.message >= 0x0200u && msg.message <= 0x020Eu) {
            put("  queued");
            field("msg", msg.message);
            put("\r\n");
        }
    }
    shown();
}

/* 列に積んであるメッセージを残したまま押しを送る。上げはその後ろに投函する。 */
static void press_queued(const char *name, UINT down, UINT up, WPARAM keys, int x, int y) {
    DWORD answer;
    put(name);
    put(":\r\n");
    PostMessageA(tree, up, 0, point(x, y));
    pressed.x = x;
    pressed.y = y;
    logging = TRUE;
    answer = (DWORD)SendMessageA(tree, down, keys, point(x, y));
    logging = FALSE;
    report(answer);
}

/* 押しを送る。上げは先に投函しておく。 */
static void press(const char *name, UINT down, UINT up, WPARAM keys, int x, int y) {
    pump();
    press_queued(name, down, up, keys, x, y);
}

static void send(const char *name, UINT message, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    put(name);
    put(":\r\n");
    logging = TRUE;
    answer = (DWORD)SendMessageA(tree, message, wparam, lparam);
    logging = FALSE;
    report(answer);
}

/* 焦点を親へ戻してから木を壊す。 */
static void close_tree(HWND parent) {
    SetFocus(parent);
    DestroyWindow(tree);
}

/* 押す前の行の並び: 縦の位置ごとの当たりと、最初に見える項目。 */
static void rows(void) {
    static const int ys[6] = {8, 28, 48, 68, 79, 88};
    int at;
    BOOL was = logging;
    logging = FALSE;
    put("rows:");
    field("top", number(next(5u, NULL)));
    field("count", (DWORD)SendMessageA(tree, 0x1110u, 0, 0));
    put("\r\n");
    for (at = 0; at < 6; at++) {
        struct {
            POINT point;
            UINT flags;
            HANDLE item;
        } hit;
        hit.point.x = 40;
        hit.point.y = ys[at];
        hit.flags = 0;
        hit.item = NULL;
        SendMessageA(tree, 0x1111u, 0, (LPARAM)&hit);
        put("  y");
        field("at", (DWORD)ys[at]);
        field("flags", hit.flags);
        field("item", number(hit.item));
        put("\r\n");
    }
    logging = was;
}

static void clicks(HWND parent) {
    open(parent, 0x0007u);
    press("label.cherry", 0x0201u, 0x0202u, 1, 45, 8);
    press("label.cherry.again", 0x0201u, 0x0202u, 1, 45, 8);
    press("button.cherry", 0x0201u, 0x0202u, 1, 8 + 0, 8);
    press("button.cherry.line", 0x0201u, 0x0202u, 1, 27, 8);
    press("right.of.label", 0x0201u, 0x0202u, 1, 140, 26);
    press("indent", 0x0201u, 0x0202u, 1, 3, 26);
    rows();
    press("below", 0x0201u, 0x0202u, 1, 40, 79);
    press("double.cherry", 0x0203u, 0x0202u, 1, 45, 8);
    press("double.cherry.again", 0x0203u, 0x0202u, 1, 45, 8);
    press("double.leaf", 0x0203u, 0x0202u, 1, 45, 26);
    press("right.label", 0x0204u, 0x0205u, 2, 45, 44);
    press("right.nothing", 0x0204u, 0x0205u, 2, 140, 79);
    clicked = 1;
    press("answered.label", 0x0201u, 0x0202u, 1, 45, 44);
    press("answered.double", 0x0203u, 0x0202u, 1, 45, 8);
    press("answered.right", 0x0204u, 0x0205u, 2, 45, 44);
    clicked = 0;
    send("up.alone", 0x0202u, 0, point(45, 8));
    send("move", 0x0200u, 0, point(45, 8));
    send("right.up.alone", 0x0205u, 0, point(45, 8));
    close_tree(parent);
}

static void drags(HWND parent) {
    open(parent, 0x0007u);
    pump();
    put("drag:\r\n");
    PostMessageA(tree, 0x0200u, 1, point(90, 40));
    PostMessageA(tree, 0x0202u, 0, point(90, 40));
    logging = TRUE;
    line("  answer", (DWORD)SendMessageA(tree, 0x0201u, 1, point(45, 8)));
    logging = FALSE;
    pump();
    shown();
    close_tree(parent);
    open(parent, 0x0017u);
    pump();
    put("drag.disabled:\r\n");
    PostMessageA(tree, 0x0200u, 1, point(90, 40));
    PostMessageA(tree, 0x0202u, 0, point(90, 40));
    logging = TRUE;
    line("  answer", (DWORD)SendMessageA(tree, 0x0201u, 1, point(45, 8)));
    logging = FALSE;
    pump();
    shown();
    close_tree(parent);
}

/* 右のボタンの引きずりと、焦点の無い木の選び済みの項目の押し。 */
static void others(HWND parent) {
    open(parent, 0x0007u);
    pump();
    put("drag.right:\r\n");
    PostMessageA(tree, 0x0200u, 2, point(90, 40));
    PostMessageA(tree, 0x0205u, 0, point(90, 40));
    logging = TRUE;
    line("  answer", (DWORD)SendMessageA(tree, 0x0204u, 2, point(45, 8)));
    logging = FALSE;
    pump();
    shown();
    select_item(9, 1);
    SetFocus(parent);
    press("selected.unfocused", 0x0201u, 0x0202u, 1, 45, 8);
    SetFocus(parent);
    press("button.unfocused", 0x0201u, 0x0202u, 1, 8, 8);
    press("control.label", 0x0201u, 0x0202u, 9, 45, 26);
    press("shift.label", 0x0201u, 0x0202u, 5, 45, 44);
    press("middle.label", 0x0207u, 0x0208u, 0x10, 45, 26);
    close_tree(parent);
}

static void cursor(int x, int y) {
    POINT at;
    at.x = x;
    at.y = y;
    ClientToScreen(tree, &at);
    SetCursorPos(at.x, at.y);
}

/* 押した点からの動きの幅と、引きずりの前の Esc。 */
static void reach(HWND parent) {
    static const int offsets[10][2] = {{0, 0}, {3, 0}, {4, 0}, {5, 0}, {-4, 0}, {-5, 0}, {0, 3}, {0, 4}, {0, -4}, {0, -5}};
    int at;
    for (at = 0; at < 10; at++) {
        open(parent, 0x0007u);
        pump();
        put("reach:");
        field("x", (DWORD)offsets[at][0]);
        field("y", (DWORD)offsets[at][1]);
        put("\r\n");
        /* 投函した移動の MSG.pt は lparam の値になるので、押した点の画面の座標からずらして渡す。 */
        {
            POINT from;
            from.x = 45;
            from.y = 8;
            ClientToScreen(tree, &from);
            PostMessageA(tree, 0x0200u, 1, point(from.x + offsets[at][0], from.y + offsets[at][1]));
        }
        press_queued("moved", 0x0201u, 0x0202u, 1, 45, 8);
        close_tree(parent);
    }
    open(parent, 0x0007u);
    pump();
    PostMessageA(tree, 0x0100u, 0x1B, 0);
    PostMessageA(tree, 0x0200u, 1, point(90, 40));
    press_queued("escape", 0x0201u, 0x0202u, 1, 45, 8);
    {
        MSG msg;
        DWORD left = 0;
        while (PeekMessageA(&msg, NULL, 0x0100u, 0x0109u, 1)) {
            left++;
        }
        line("  keys.left", left != 0);
    }
    close_tree(parent);
    open(parent, 0x0007u);
    pump();
    PostMessageA(tree, 0x0204u, 2, point(45, 8));
    PostMessageA(tree, 0x0200u, 3, point(90, 40));
    press_queued("other.button", 0x0201u, 0x0202u, 1, 45, 8);
    close_tree(parent);
}

/* 投函した移動と自分のメッセージの MSG.pt が、lparam と別のカーソルの点のどちらになるか。 */
static void posted_point(HWND parent) {
    static const UINT messages[14] = {0x0200u, 0x0201u, 0x0209u, 0x020Au, 0x020Bu, 0x020Eu, 0x00A0u, 0x00A1u, 0x00ADu, 0x0100u, 0x007Bu, 0x02A1u, 0x0400u, 0x01FFu};
    int at;
    for (at = 0; at < 14; at++) {
        MSG msg;
        open(parent, 0x0007u);
        pump();
        put("posted.point:");
        field("message", messages[at]);
        put("\r\n");
        cursor(45, 8);
        PostMessageA(tree, messages[at], 1, point(100, 50));
        if (PeekMessageA(&msg, NULL, messages[at], messages[at], 1)) {
            line("  raw.x", (DWORD)msg.pt.x);
            line("  raw.y", (DWORD)msg.pt.y);
        }
        close_tree(parent);
    }
    {
        MSG msg;
        cursor(45, 8);
        put("posted.thread:\r\n");
        PostThreadMessageA(GetCurrentThreadId(), 0x0200u, 1, point(100, 50));
        if (PeekMessageA(&msg, NULL, 0x0200u, 0x0200u, 1)) {
            line("  raw.x", (DWORD)msg.pt.x);
            line("  raw.y", (DWORD)msg.pt.y);
        }
    }
}

/* 焦点の無い木の名前でない所の押し、右の押し、ボタンのダブルクリック。 */
static void unfocused(HWND parent) {
    static const int xs[3] = {3, 140, 45};
    int at;
    for (at = 0; at < 3; at++) {
        open(parent, 0x0007u);
        SetFocus(parent);
        press("left.unfocused", 0x0201u, 0x0202u, 1, xs[at], at == 2 ? 75 : 26);
        SetFocus(parent);
        press("right.unfocused", 0x0204u, 0x0205u, 2, xs[at], at == 2 ? 75 : 26);
        SetFocus(parent);
        press("double.unfocused", 0x0203u, 0x0202u, 1, xs[at], at == 2 ? 75 : 26);
        close_tree(parent);
    }
    open(parent, 0x0007u);
    SetFocus(parent);
    press("double.label.unfocused", 0x0203u, 0x0202u, 1, 45, 8);
    close_tree(parent);
    open(parent, 0x0007u);
    press("double.button", 0x0203u, 0x0202u, 1, 8, 8);
    press("right.button", 0x0204u, 0x0205u, 2, 8, 8);
    close_tree(parent);
}

/* 行の多い木の送り。 */
static void tall(HWND parent) {
    int at;
    open(parent, 0x0007u);
    for (at = 0; at < 30; at++) {
        insert((HANDLE)0xFFFF0000u, "more", 100 + at, 0);
    }
    send("page.down", 0x0115u, 3, 0);
    send("page.down.again", 0x0115u, 3, 0);
    send("page.up", 0x0115u, 2, 0);
    send("wheel.down.part", 0x020Au, 0xFFC40000u, point(10, 10));
    send("wheel.up.part", 0x020Au, 0x003C0000u, point(10, 10));
    send("wheel.down.two", 0x020Au, 0xFF100000u, point(10, 10));
    send("wheel.down.third", 0x020Au, 0xFFD80000u, point(10, 10));
    send("wheel.up", 0x020Au, 0x00780000u, point(10, 10));
    send("wheel.up.again", 0x020Au, 0x00780000u, point(10, 10));
    send("wheel.down", 0x020Au, 0xFF880000u, point(10, 10));
    send("wheel.down.again", 0x020Au, 0xFF880000u, point(10, 10));
    send("wheel.up.after", 0x020Au, 0x00780000u, point(10, 10));
    close_tree(parent);
}

static void scrolls(HWND parent) {
    open(parent, 0x0007u);
    expand(1);
    expand(5);
    expand(3);
    send("line.down", 0x0115u, 1, 0);
    send("line.down.again", 0x0115u, 1, 0);
    send("line.up", 0x0115u, 0, 0);
    send("page.down", 0x0115u, 3, 0);
    send("page.up", 0x0115u, 2, 0);
    send("bottom", 0x0115u, 7, 0);
    send("top", 0x0115u, 6, 0);
    send("thumb.track", 0x0115u, (3u << 16) | 5u, 0);
    send("thumb.position", 0x0115u, (1u << 16) | 4u, 0);
    send("end.scroll", 0x0115u, 8, 0);
    send("wheel.down", 0x020Au, 0xFF880000u, point(10, 10));
    send("wheel.up", 0x020Au, 0x00780000u, point(10, 10));
    send("wheel.part", 0x020Au, 0xFFC40000u, point(10, 10));
    send("wheel.part.again", 0x020Au, 0xFFC40000u, point(10, 10));
    send("horizontal", 0x0114u, 1, 0);
    close_tree(parent);
}

/* キーの操作が親へ知らせる UI の状態 (WM_CHANGEUISTATE) を、キーと今の状態ごとに調べる。 */
static void cues(HWND parent) {
    /* VK_F10 は離したときに親の既定の手続きがメニューを開いて待つので、入れない。 */
        static const UINT keys[13] = {0x28u, 0x28u, 0x26u, 0x09u, 0x1Bu, 0x41u, 0x20u, 0x10u, 0x12u, 0x25u, 0x11u, 0x14u, 0x2Du};
    int round;
    for (round = 0; round < 2; round++) {
        int at;
        open(parent, 0x0007u);
        SetFocus(tree);
        pump();
        for (at = 0; at < 13; at++) {
            put("cue:");
            field("round", (DWORD)round);
            field("key", keys[at]);
            field("state", (DWORD)SendMessageA(tree, 0x0129u, 0, 0));
            field("parent", (DWORD)SendMessageA(parent, 0x0129u, 0, 0));
            put("\r\n");
            logging = TRUE;
            SendMessageA(tree, 0x0100u, keys[at], 0);
            SendMessageA(tree, 0x0101u, keys[at], 0);
            logging = FALSE;
        }
        {
            static const UINT sent[8][2] = {{0x0105u, 0x41u}, {0x0102u, 0x61u}, {0x0102u, 0x62u}, {0x0104u, 0x41u}, {0x0104u, 0x28u}, {0x0104u, 0x26u}, {0x0104u, 0x12u}, {0x0102u, 0x20u}};
            for (at = 0; at < 8; at++) {
                put("cue.other:");
                field("message", sent[at][0]);
                field("key", sent[at][1]);
                put("\r\n");
                SendMessageA(tree, 0x110Bu, 9, (LPARAM)next(0u, NULL));
                logging = TRUE;
                field("  answer", (DWORD)SendMessageA(tree, sent[at][0], sent[at][1], 0));
                put("\r\n");
                logging = FALSE;
            }
        }
        SetFocus(parent);
        put("cue.unfocused:\r\n");
        logging = TRUE;
        field("  down", (DWORD)SendMessageA(tree, 0x0100u, 0x28u, 0));
        field("  char", (DWORD)SendMessageA(tree, 0x0102u, 0x62u, 0));
        put("\r\n");
        logging = FALSE;
        close_tree(parent);
        /* 二巡目は親の状態を隠した形へ戻してから問う。 */
        SendMessageA(parent, 0x0128u, 0x00030001u, 0);
    }
}

/* WM_CHAR の打って探すのが、焦点のどの様子で働くか。 */
static void typing_focus(HWND parent) {
    static const char *const names[4] = {"never.zero:", "never.one:", "lost.one:", "held.one:"};
    int at;
    for (at = 0; at < 4; at++) {
        open(parent, 0x0007u);
        SetFocus(parent);
        if (at >= 2) {
            SetFocus(tree);
        }
        if (at == 2) {
            SetFocus(parent);
        }
        pump();
        SendMessageA(tree, 0x110Bu, 9, (LPARAM)next(0u, NULL));
        put(names[at]);
        put("\r\n");
        line("  focus", (DWORD)(GetFocus() == tree));
        logging = TRUE;
        field("  answer", (DWORD)SendMessageA(tree, 0x0102u, 0x62u, at == 0 ? 0 : 1));
        put("\r\n");
        logging = FALSE;
        shown();
        close_tree(parent);
    }
    {
        /* 直前のキー (二つまで) と焦点ごとの、続く三つの字の答え。 */
        static const UINT keys[12][2] = {{0x6Bu, 0}, {0x6Du, 0}, {0x6Au, 0x6Au}, {0x08u, 0x08u}, {0xBBu, 0}, {0xBDu, 0}, {0x6Fu, 0}, {0x6Au, 0x28u}, {0x108u, 0}, {0x16Au, 0}, {0x06Bu, 0x06Du}, {0x25u, 0x25u}};
        int focused;
        for (focused = 0; focused < 1; focused++) {
            for (at = 0; at < 12; at++) {
                int press;
                open(parent, 0x0007u);
                if (focused) {
                    SetFocus(tree);
                } else {
                    SetFocus(parent);
                }
                pump();
                SendMessageA(tree, 0x110Bu, 9, (LPARAM)next(0u, NULL));
                for (press = 0; press < 2; press++) {
                    if (keys[at][press] != 0) {
                        /* 0x100 を足した番号は WM_SYSKEYDOWN で送る。 */
                        SendMessageA(tree, keys[at][press] >= 0x100u ? 0x0104u : 0x0100u, keys[at][press] & 0xFFu, 1);
                    }
                }
                put("after.key:");
                field("focused", (DWORD)focused);
                field("first", keys[at][0]);
                field("then", keys[at][1]);
                field("b", (DWORD)SendMessageA(tree, 0x0102u, 0x62u, 1));
                field("a", (DWORD)SendMessageA(tree, 0x0102u, 0x61u, 1));
                field("f", (DWORD)SendMessageA(tree, 0x0102u, 0x66u, 1));
                put("\r\n");
                shown();
                close_tree(parent);
            }
        }
    }
}

/* 親が TVN_KEYDOWN に 1 を返したキーの後の字。 */
static void answered_keys(HWND parent) {
    static const UINT keys[3] = {0x6Au, 0x08u, 0x28u};
    int at;
    for (at = 0; at < 3; at++) {
        open(parent, 0x0007u);
        pump();
        SendMessageA(tree, 0x110Bu, 9, (LPARAM)next(0u, NULL));
        put("answered:");
        field("key", keys[at]);
        put("\r\n");
        answered = TRUE;
        logging = TRUE;
        field("  down", (DWORD)SendMessageA(tree, 0x0100u, keys[at], 1));
        put("\r\n");
        field("  b", (DWORD)SendMessageA(tree, 0x0102u, 0x62u, 1));
        put("\r\n");
        logging = FALSE;
        answered = FALSE;
        /* 捨てる数がキーの分と戻り値の分で積まれるかを、続く二字で見る。 */
        field("  a", (DWORD)SendMessageA(tree, 0x0102u, 0x61u, 1));
        field("f", (DWORD)SendMessageA(tree, 0x0102u, 0x66u, 1));
        put("\r\n");
        shown();
        close_tree(parent);
    }
}

/* 全ての仮想キーの動き: 選びと開き、最初の行、続く字の答えが変わるものだけを書く。 */
static void all_keys(HWND parent) {
    static unsigned char state[256];
    UINT code;
    /* 何も押さない・Shift・Ctrl・両方・末尾まで送った後の Ctrl の五回。 */
    for (code = 0; code < 1280; code++) {
        UINT key = code & 0xFFu;
        UINT held = code >> 8;
        DWORD answer;
        DWORD caret;
        DWORD top;
        DWORD opened;
        DWORD swallowed;
        open(parent, 0x0007u);
        SendMessageA(tree, 0x1102u, 2, (LPARAM)next(4u, next(0u, NULL)));
        SendMessageA(tree, 0x1102u, 2, (LPARAM)next(0u, NULL));
        SendMessageA(tree, 0x110Bu, 9, (LPARAM)next(1u, next(4u, next(0u, NULL))));
        GetKeyboardState(state);
        state[0x10] = held == 1 || held == 3 ? 0x80 : 0;
        state[0x11] = held >= 2 ? 0x80 : 0;
        SetKeyboardState(state);
        if (held == 4) {
            SendMessageA(tree, 0x0100u, 0x23u, 1);
        }
        answer = (DWORD)SendMessageA(tree, 0x0100u, key, 1);
        caret = number(next(9u, NULL));
        top = number(next(5u, NULL));
        opened = 0;
        {
            HANDLE row;
            for (row = next(0u, NULL); row != NULL; row = next(6u, row)) {
                opened++;
            }
        }
        swallowed = (DWORD)SendMessageA(tree, 0x0102u, 0x71u, 1);
        state[0x10] = 0;
        state[0x11] = 0;
        SetKeyboardState(state);
        if (answer != 0 || swallowed != 0 || caret != 5 || top != (held == 4 ? 5u : 1u) || opened != 6) {
            put("vk:");
            field("held", held);
            field("key", key);
            field("answer", answer);
            field("caret", caret);
            field("top", top);
            field("visible", opened);
            field("swallowed", swallowed);
            put("\r\n");
        }
        close_tree(parent);
    }
}

/* 開いた後の送り。高さと、開く前の選びや送りと、開く項目を変える。 */
static void reveal_one(HWND parent, const char *name, int height, int first, int scrolled, int opened, int again) {
    logging = FALSE;
    create(parent, 0x0007u, 150, height);
    fill();
    if (first != 0) {
        expand(first);
    }
    if (again != 0) {
        expand(again);
    }
    SendMessageA(tree, 0x0115u, (WPARAM)scrolled, 0);
    put(name);
    put(":\r\n");
    shown();
    expand(opened);
    put("  opened:\r\n");
    shown();
    close_tree(parent);
}

/* 畳んだ親の中の項目を開いたときの送り: 高さと、先に開く根と、送りを変える。 */
static void reveal_hidden(HWND parent, int height, int roots, int scrolled) {
    logging = FALSE;
    create(parent, 0x0007u, 150, height);
    fill();
    if (roots != 0) {
        expand(3);
    }
    insert(items[6], "lime", 9, 0);
    SendMessageA(tree, 0x0115u, (WPARAM)scrolled, 0);
    put("hidden.more:");
    field("height", (DWORD)height);
    field("roots", (DWORD)roots);
    field("scrolled", (DWORD)scrolled);
    put("\r\n");
    shown();
    expand(5);
    put("  opened:\r\n");
    shown();
    expand(6);
    put("  opened.again:\r\n");
    shown();
    close_tree(parent);
}

/* 開く項目の末の子は見えて、その子の子が見えないときの送り。 */
static void reveal_nested(HWND parent) {
    logging = FALSE;
    create(parent, 0x0007u, 150, 80);
    fill();
    insert(items[8], "lime", 9, 0);
    expand(3);
    expand(8);
    SendMessageA(tree, TVM_EXPAND, 1, (LPARAM)items[3]);
    SendMessageA(tree, 0x0115u, 6, 0);
    put("nested:\r\n");
    shown();
    expand(3);
    put("  opened:\r\n");
    shown();
    close_tree(parent);
}

static void reveals(HWND parent) {
    /* scrolled は WM_VSCROLL の要求 (6 は先頭、7 は末尾)。 */
    reveal_one(parent, "fits", 80, 0, 6, 1, 0);
    reveal_one(parent, "below", 80, 1, 6, 3, 5);
    reveal_one(parent, "tall.children", 40, 0, 6, 1, 0);
    reveal_one(parent, "tall.middle", 40, 1, 6, 5, 0);
    reveal_one(parent, "above", 40, 1, 7, 5, 3);
    reveal_one(parent, "above.root", 40, 3, 7, 1, 0);
    reveal_one(parent, "hidden", 40, 0, 6, 5, 0);
    reveal_one(parent, "again", 40, 1, 6, 1, 0);
    reveal_one(parent, "leaf", 40, 1, 6, 8, 0);
    reveal_hidden(parent, 18, 0, 6);
    reveal_hidden(parent, 40, 1, 6);
    reveal_hidden(parent, 40, 1, 7);
    reveal_hidden(parent, 80, 0, 6);
    reveal_nested(parent);
}

void entry(void) {
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("treemouse: start\r\n");
    parent = parent_window(proc, 0x00CF0000u);
    clicks(parent);
    put("== drags\r\n");
    drags(parent);
    put("== others\r\n");
    others(parent);
    put("== unfocused\r\n");
    unfocused(parent);
    put("== reach\r\n");
    posted_point(parent);
    reach(parent);
    put("== tall\r\n");
    tall(parent);
    put("== scrolls\r\n");
    scrolls(parent);
    put("== cues\r\n");
    cues(parent);
    put("== typing\r\n");
    typing_focus(parent);
    answered_keys(parent);
    put("== keys\r\n");
    all_keys(parent);
    put("== reveals\r\n");
    reveals(parent);
    put("treemouse: end\r\n");
    ExitProcess(42);
}
