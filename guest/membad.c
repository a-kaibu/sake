/*
 * 悪いポインタを API に渡したときの実機の挙動 (docs/apis.toml の 読めない*・書けない* の測定)。
 *
 * 測る型:
 * - NULL (0) と小さい番地 (1) と解放済みの番地 (読めない・書けない)
 * - ページの縁: 有効なページの末尾に置いて、次のページは NOACCESS — 部分的に読める入力と
 *   部分的に書ける出力。API が縁をまたいで読み書きするか、弾くか、例外にするかを見る
 *
 * 各々の組は SEH の登録の中で呼び、例外 (0xC0000005 など) なら caught に番号を残して抜け出す。
 * 抜け出さなければ戻り値と最後のエラーを書く。
 */
#include "seh.h"

int _fltused = 0;

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(LPVOID address, SIZE_T size, DWORD type);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char * out);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char * out, char **part);
IMPORT int WINAPI CombineTransform(void *out, const void *a, const void *b);
IMPORT int WINAPI GetViewportExtEx(HANDLE dc, void *out);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HANDLE dc, int w, int h);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE obj);
IMPORT int WINAPI AdjustWindowRect(void *rect, DWORD style, int menu);
IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT int WINAPI CopyRect(void *dst, const void *src);
IMPORT int WINAPI InflateRect(void *rect, int dx, int dy);
IMPORT int WINAPI SetRect(void *rect, int l, int t, int r, int b);
IMPORT int WINAPI IsRectEmpty(const void *rect);
IMPORT int WINAPI EqualRect(const void *a, const void *b);
IMPORT int WINAPI FillRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI FrameRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI GetClientRect(HANDLE wnd, void *rect);
IMPORT HANDLE WINAPI GetStockObject(int which);
IMPORT int WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR text, int len, void *out);
IMPORT int WINAPI GetTextMetricsA(HANDLE dc, void *out);
IMPORT int WINAPI TextOutA(HANDLE dc, int x, int y, LPCSTR text, int len);
IMPORT int WINAPI GetObjectA(HANDLE obj, int size, void *out);
IMPORT DWORD WINAPI GetPaletteEntries(HANDLE pal, DWORD first, DWORD count, void *out);
IMPORT HANDLE WINAPI CreatePalette(const void *plpal);
IMPORT int WINAPI GetCharWidth32A(HANDLE dc, DWORD first, DWORD last, void *out);
IMPORT DWORD WINAPI CharLowerA(char * text);
IMPORT int WINAPI GetKeyboardState(void *out);
IMPORT int WINAPI Polygon(HANDLE dc, const void *points, int count);
IMPORT int WINAPI Polyline(HANDLE dc, const void *points, int count);
IMPORT int WINAPI FillRgn(HANDLE dc, HANDLE rgn, HANDLE brush);
IMPORT HANDLE WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT int WINAPI GetClipBox(HANDLE dc, void *rect);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT int WINAPI Rectangle(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI ExtTextOutA(HANDLE dc, int x, int y, DWORD options, const void *rect, LPCSTR text, DWORD len, const void *dx);
IMPORT int WINAPI DrawTextA(HANDLE dc, LPCSTR text, int len, void *rect, DWORD format);
IMPORT int WINAPI GetWindowRect(HANDLE wnd, void *rect);
IMPORT HANDLE WINAPI GetForegroundWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_RELEASE 0x8000u
#define PAGE_READWRITE 0x04u
#define PAGE_NOACCESS 0x01u

DWORD __cdecl unwind_to(Registration *target, ExceptionRecord *record, DWORD value);
__asm__(".text\n"
        ".globl _unwind_to\n"
        "_unwind_to:\n\t"
        "pushl %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "pushl 28(%esp)\n\t"
        "pushl 28(%esp)\n\t"
        "pushl $0\n\t"
        "pushl 32(%esp)\n\t"
        "call *\"__imp__RtlUnwind@16\"\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

/* 捕まえた例外の番号 (0 なら例外は無かった)。 */
static DWORD caught_code;
static DWORD call_args[4];
static DWORD call_kind;
static DWORD call_result;

static int __cdecl on_bad(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught_code = record->code;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void body(void) {
    switch (call_kind) {
    case 1: call_result = GetFileAttributesA((LPCSTR)call_args[0]); break;
    case 2: call_result = GetCurrentDirectoryA(260, (char *)call_args[0]); break;
    case 3: call_result = lstrlenA((LPCSTR)call_args[0]); break;
    case 4: call_result = (DWORD)CombineTransform((void *)call_args[0], (const void *)call_args[1], (const void *)call_args[2]); break;
    case 5: call_result = (DWORD)GetViewportExtEx((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 6: call_result = (DWORD)AdjustWindowRect((void *)call_args[0], call_args[1], 0); break;
    case 7: call_result = (DWORD)GetFullPathNameA((LPCSTR)call_args[0], call_args[1], (char *)call_args[2], NULL); break;
    case 8: call_result = (DWORD)CopyRect((void *)call_args[0], (const void *)call_args[1]); break;
    case 9: call_result = (DWORD)InflateRect((void *)call_args[0], 1, 1); break;
    case 10: call_result = (DWORD)SetRect((void *)call_args[0], 1, 1, 2, 2); break;
    case 11: call_result = (DWORD)IsRectEmpty((const void *)call_args[0]); break;
    case 12: call_result = (DWORD)EqualRect((const void *)call_args[0], (const void *)call_args[1]); break;
    case 13: call_result = (DWORD)FillRect((HANDLE)call_args[0], (const void *)call_args[1], (HANDLE)call_args[2]); break;
    case 14: call_result = (DWORD)GetClientRect((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 15: call_result = (DWORD)GetTextExtentPoint32A((HANDLE)call_args[0], (LPCSTR)call_args[1], 2, (void *)call_args[2]); break;
    case 16: call_result = (DWORD)GetTextMetricsA((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 17: call_result = (DWORD)TextOutA((HANDLE)call_args[0], 0, 0, (LPCSTR)call_args[1], 2); break;
    case 18: call_result = (DWORD)GetObjectA((HANDLE)call_args[0], 24, (void *)call_args[1]); break;
    case 19: call_result = (DWORD)GetPaletteEntries((HANDLE)call_args[0], 0, 1, (void *)call_args[1]); break;
    case 20: call_result = (DWORD)GetCharWidth32A((HANDLE)call_args[0], 0x41, 0x41, (void *)call_args[1]); break;
    case 21: call_result = (DWORD)CharLowerA((char *)call_args[0]); break;
    case 22: call_result = (DWORD)GetKeyboardState((void *)call_args[0]); break;
    case 23: call_result = (DWORD)Polygon((HANDLE)call_args[0], (const void *)call_args[1], 3); break;
    case 24: call_result = (DWORD)FillRgn((HANDLE)call_args[0], (HANDLE)call_args[1], (HANDLE)call_args[2]); break;
    case 25: call_result = (DWORD)GetClipBox((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 26: call_result = (DWORD)ExtTextOutA((HANDLE)call_args[0], 0, 0, 0, NULL, (LPCSTR)call_args[1], 2, NULL); break;
    case 27: call_result = (DWORD)DrawTextA((HANDLE)call_args[0], (LPCSTR)call_args[1], 2, (void *)call_args[2], 0); break;
    case 28: call_result = (DWORD)GetWindowRect((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 98:
        /* ハーネスの検証: 縁の文字列を素直に読む — 例外にならず 'a' が読めるはず */
        call_result = *(volatile char *)call_args[0];
        break;
    case 99:
        /* ハーネスの検証: 番地 1 を素直に読む — 必ず例外になる */
        call_result = *(volatile DWORD *)1;
        break;
    case 100:
        /* ハーネスの検証: NOACCESS のページを素直に読む — 必ず例外になる */
        call_result = *(volatile char *)call_args[0];
        break;
    default: call_result = 0xdead; break;
    }
}

static void measure(const char *name, DWORD kind, DWORD a0, DWORD a1, DWORD a2) {
    Registration frame;
    DWORD escaped;
    caught_code = 0;
    call_kind = kind;
    call_args[0] = a0;
    call_args[1] = a1;
    call_args[2] = a2;
    SetLastError(0x1234u);
    put(name);
    escaped = attempt(&frame, on_bad, body);
    if (escaped) {
        line(" caught", caught_code);
    } else {
        line(" ret", call_result);
        line(" error", GetLastError());
    }
}

/* 2 ページの確保で、2 ページ目を NOACCESS にする。有効なページの末尾のアドレスを返す。 */
static char *guarded_page_end;
static char *guarded_page_end2;
static char *pages;
static char *pages2;
static char *readonly_page;
static DWORD freed_ok;

static void setup_pages(void) {
    DWORD old;
    pages = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(pages + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    guarded_page_end = pages + 0x1000;
    pages2 = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(pages2 + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    guarded_page_end2 = pages2 + 0x1000;
    readonly_page = (char *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    readonly_page[0] = 1;
    VirtualProtect(readonly_page, 0x1000, 0x02 /* PAGE_READONLY */, &old);
}

void entry(void) {
    DWORD freed;
    HANDLE dc;
    char *edge;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("membad: start\r\n");

    setup_pages();
    line("pages", (DWORD)pages);

    /* 解放済みの番地 */
    {
        char *tmp = (char *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        freed = (DWORD)tmp;
        freed_ok = (DWORD)VirtualFree(tmp, 0, MEM_RELEASE);
    }
    line("free_ok", freed_ok);
    line("ropage", (DWORD)readonly_page);

    /* 入力の文字列は誰も書かない領域 2 の中盤に置く (出力の測定が頁の末尾を汚すので、
       縁の置き場は入力と出力で分ける) */
    edge = pages2 + 0x800;
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 0;
    /* 縁またぎ: 第 2 の領域の最後のバイトが 'x' で、0 は読めないページにある */
    *(guarded_page_end2 - 1) = 'x';

    GetSystemMetrics(0);
    measure("selftest.read1", 99, 0, 0, 0);
    measure("selftest.edge_read", 98, (DWORD)(guarded_page_end - 3), 0, 0);
    measure("selftest.guard_read", 100, (DWORD)guarded_page_end, 0, 0);

    /* GetFileAttributesA — 文字列の読み */
    measure("attr.null", 1, 0, 0, 0);
    measure("attr.one", 1, 1, 0, 0);
    measure("attr.freed", 1, freed, 0, 0);
    measure("attr.edge_ok", 1, (DWORD)edge, 0, 0);
    measure("attr.edge_nonul", 1, (DWORD)(guarded_page_end2 - 1), 0, 0);

    /* lstrlenA — CRT でない kernel32 の素直な読み */
    measure("lstrlen.null", 3, 0, 0, 0);
    measure("lstrlen.one", 3, 1, 0, 0);
    measure("lstrlen.edge_ok", 3, (DWORD)edge, 0, 0);
    measure("lstrlen.edge_nonul", 3, (DWORD)(guarded_page_end2 - 1), 0, 0);

    /* GetCurrentDirectoryA — 出力の書き */
    measure("curdir.null", 2, 0, 0, 0);
    measure("curdir.one", 2, 1, 0, 0);
    measure("curdir.freed", 2, freed, 0, 0);
    measure("curdir.edge", 2, (DWORD)(guarded_page_end - 4), 0, 0);
    measure("curdir.readonly", 2, (DWORD)readonly_page, 0, 0);

    /* GetFullPathNameA — 名前は有効で出力先が縁 */
    measure("fullpath.control", 7, (DWORD)"ab", 260, (DWORD)pages);
    measure("fullpath.edge_out", 7, (DWORD)"ab", 260, (DWORD)(guarded_page_end - 4));
    measure("fullpath.out_null", 7, (DWORD)"ab", 260, 0);

    {
        /* 単位 xform を pages に置く: {1,0,0,1,0,0} float */
        float *xf = (float *)pages;
        xf[0] = 1.0f; xf[1] = 0.0f; xf[2] = 0.0f; xf[3] = 1.0f; xf[4] = 0.0f; xf[5] = 0.0f;
        xf[6] = 1.0f; xf[7] = 0.0f; xf[8] = 0.0f; xf[9] = 1.0f; xf[10] = 0.0f; xf[11] = 0.0f;
    }
    /* CombineTransform — 入力 2 つと出力 */
    measure("xform.in_null", 4, (DWORD)pages, 0, (DWORD)pages);
    measure("xform.in_freed", 4, (DWORD)pages, freed, (DWORD)pages);
    measure("xform.out_null", 4, 0, (DWORD)pages, (DWORD)pages);
    measure("xform.out_freed", 4, freed, (DWORD)pages, (DWORD)pages);
    measure("xform.in_edge", 4, (DWORD)pages, (DWORD)(guarded_page_end - 8), (DWORD)pages);
    measure("xform.out_edge", 4, (DWORD)(guarded_page_end - 8), (DWORD)pages, (DWORD)pages);
    measure("xform.out_readonly", 4, (DWORD)readonly_page, (DWORD)pages, (DWORD)pages);
    measure("xform.control", 4, (DWORD)pages, (DWORD)pages, (DWORD)pages);

    /* GetViewportExtEx — メモリ DC で出力先だけ変える */
    dc = CreateCompatibleDC(NULL);
    /* 既定の 1 ビットのビットマップのままだと描画系が測れないので、色のビットマップを選ぶ */
    SelectObject(dc, CreateCompatibleBitmap(dc, 16, 16));
    line("dc", (DWORD)dc);
    measure("vpext.null", 5, (DWORD)dc, 0, 0);
    measure("vpext.freed", 5, (DWORD)dc, freed, 0);
    measure("vpext.edge", 5, (DWORD)dc, (DWORD)(guarded_page_end - 4), 0);
    measure("vpext.readonly", 5, (DWORD)dc, (DWORD)readonly_page, 0);

    {
        /* 有効な矩形 [1,1,2,2] を pages + 0x40 に置く */
        DWORD *rc = (DWORD *)(pages + 0x40);
        rc[0] = 1; rc[1] = 1; rc[2] = 2; rc[3] = 2;
    }

    /* CopyRect — 出力と入力 */
    measure("copyr.out_null", 8, 0, (DWORD)(pages + 0x40), 0);
    measure("copyr.out_ro", 8, (DWORD)readonly_page, (DWORD)(pages + 0x40), 0);
    measure("copyr.out_edge", 8, (DWORD)(guarded_page_end - 8), (DWORD)(pages + 0x40), 0);
    measure("copyr.in_null", 8, (DWORD)pages, 0, 0);
    measure("copyr.in_ro_edge", 8, (DWORD)pages, (DWORD)(guarded_page_end - 8), 0);

    /* InflateRect — 読み書き同じ場所 */
    measure("infl.null", 9, 0, 0, 0);
    measure("infl.ro", 9, (DWORD)readonly_page, 0, 0);
    measure("infl.edge", 9, (DWORD)(guarded_page_end - 8), 0, 0);

    /* SetRect — 書くだけ */
    measure("setr.null", 10, 0, 0, 0);
    measure("setr.ro", 10, (DWORD)readonly_page, 0, 0);
    measure("setr.edge", 10, (DWORD)(guarded_page_end - 8), 0, 0);

    /* IsRectEmpty — 読みだけ */
    measure("isempty.null", 11, 0, 0, 0);
    measure("isempty.edge", 11, (DWORD)(guarded_page_end - 8), 0, 0);

    /* EqualRect — 読み 2 つ */
    measure("equalr.a_null", 12, 0, (DWORD)(pages + 0x40), 0);
    measure("equalr.b_edge", 12, (DWORD)(pages + 0x40), (DWORD)(guarded_page_end - 8), 0);

    /* FillRect — 読みだけ (書かない) */

    /* GetClientRect — 出力 (ウィンドウ 0 は無効だが出力検証の順序が見える) */
    measure("clientr.ro", 14, 0, (DWORD)readonly_page, 0);

    /* GetTextExtentPoint32A — 文字列の読みと出力 */
    measure("tep.out_null", 15, (DWORD)dc, (DWORD)edge, 0);
    measure("tep.out_ro", 15, (DWORD)dc, (DWORD)edge, (DWORD)readonly_page);
    measure("tep.in_null", 15, (DWORD)dc, 0, (DWORD)pages);

    /* GetTextMetricsA — 出力 */
    measure("tm.out_ro", 16, (DWORD)dc, (DWORD)readonly_page, 0);

    /* AdjustWindowRect — RECT の読み書き */
    measure("awr.null", 6, 0, 0, 0);
    measure("awr.freed", 6, freed, 0, 0);
    measure("awr.edge", 6, (DWORD)(guarded_page_end - 8), 0, 0);
    measure("awr.readonly", 6, (DWORD)readonly_page, 0x00cf0000, 0);
    measure("awr.ones", 6, 1, 0x00cf0000, 0);




    /* GetObjectA — 出力 (ブラシの LOGBRUSH は 16 バイトだけど大きく渡す) */
    measure("getobj.out_null", 18, (DWORD)GetStockObject(4), 0, 0);
    measure("getobj.out_ro", 18, (DWORD)GetStockObject(4), (DWORD)readonly_page, 0);
    measure("getobj.out_edge", 18, (DWORD)GetStockObject(4), (DWORD)(guarded_page_end - 8), 0);

    /* GetCharWidth32A — 出力 */
    measure("gcw.out_null", 20, (DWORD)dc, 0, 0);
    measure("gcw.out_ro", 20, (DWORD)dc, (DWORD)readonly_page, 0);

    /* CharLowerA — その場の読み書き (文字列) */
    measure("clower.null", 21, 0, 0, 0);
    measure("clower.one", 21, 1, 0, 0);
    measure("clower.edge_ok", 21, (DWORD)edge, 0, 0);

    /* GetKeyboardState — 256 バイトの出力 */
    measure("kbd.null", 22, 0, 0, 0);
    measure("kbd.ro", 22, (DWORD)readonly_page, 0, 0);
    measure("kbd.edge", 22, (DWORD)(guarded_page_end - 128), 0, 0);

    /* Polygon — 点の列の読み (有効な 3 点は pages + 0x50) */
    {
        DWORD *pts = (DWORD *)(pages + 0x800);
        pts[0] = 0; pts[1] = 0; pts[2] = 10; pts[3] = 0; pts[4] = 0; pts[5] = 10;
    }
    measure("poly.in_null", 23, (DWORD)dc, 0, 0);
    measure("poly.in_edge", 23, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);

    /* FillRgn — 領域とブラシは有効 */
    {
        HANDLE rgn = CreateRectRgn(0, 0, 10, 10);
        line("rgn", (DWORD)rgn);
        measure("fillrgn.control", 24, (DWORD)dc, (DWORD)rgn, (DWORD)GetStockObject(4));
    }

    /* GetClipBox — 矩形の出力 */
    measure("clipbox.null", 25, (DWORD)dc, 0, 0);
    measure("clipbox.ro", 25, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("clipbox.edge", 25, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);


    /* 追加の測定 — 野性のポインタと制御 */
    measure("poly.in_one", 23, (DWORD)dc, 1, 0);
    measure("tm.out_null", 16, (DWORD)dc, 0, 0);
    measure("tm.out_edge", 16, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("tep.control", 15, (DWORD)dc, (DWORD)edge, (DWORD)(pages + 0x30));
    measure("tm.control", 16, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("clipbox.control", 25, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("gcw.control", 20, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("getobj.control", 18, (DWORD)GetStockObject(4), (DWORD)(pages + 0x30), 0);
    measure("getobj.out_one", 18, (DWORD)GetStockObject(4), 1, 0);
    measure("kbd.control", 22, (DWORD)(pages + 0x100), 0, 0);
    measure("poly.control", 23, (DWORD)dc, (DWORD)(pages + 0x800), 0);


    /* テキスト描画 — sake の Unsupported (既定フォントの描画) で止まるので後ろに */
    measure("textout.in_null", 17, (DWORD)dc, 0, 0);
    measure("textout.in_one", 17, (DWORD)dc, 1, 0);
    measure("exttextout.in_null", 26, (DWORD)dc, 0, 0);
    measure("drawtext.in_null", 27, (DWORD)dc, 0, (DWORD)(pages + 0x40));
    measure("drawtext.rect_null", 27, (DWORD)dc, (DWORD)edge, 0);
    measure("drawtext.rect_ro", 27, (DWORD)dc, (DWORD)edge, (DWORD)readonly_page);
    /* FillRect — sake の Unsupported で止まるので最後 */
    measure("fillr.null", 13, (DWORD)dc, 0, (DWORD)GetStockObject(4));
    measure("fillr.edge", 13, (DWORD)dc, (DWORD)(guarded_page_end - 8), (DWORD)GetStockObject(4));
    put("membad: done\r\n");
    ExitProcess(42);
}
