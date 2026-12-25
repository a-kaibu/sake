/*
 * 悪いポインタを矩形・点の入力に渡したときの GDI の挙動 (membad プローブの矩形族の抽出):
 * FrameRect・InvertRect・CreateRectRgnIndirect は矩形の語を +0xc (4 語目) から読み、NULL・野性・
 * 縁のどれでも access violation。RectVisible は SEH で保護されて FALSE。Polygon・PolylineTo の
 * 読めない点はエラーを変えずに FALSE。ExtCreateRegion は RGNDATAHEADER を +8 から読む。
 *
 * 出力は実機と偽ホストで揃う形に正規化する: ハンドルの返り値は是非だけ、違反の番地は
 * 小さい値ならそのまま・頁の住所なら縁からの差で書く (ip は DLL の住所なので書かない)。
 */
#include "sehseen.h"

#define PAGE_NOACCESS 0x01u

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HANDLE dc, int w, int h);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE obj);
IMPORT HANDLE WINAPI GetStockObject(int which);
IMPORT int WINAPI FrameRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI InvertRect(HANDLE dc, const void *rect);
IMPORT HANDLE WINAPI CreateRectRgnIndirect(const void *rect);
IMPORT int WINAPI RectVisible(HANDLE dc, const void *rect);
IMPORT HANDLE WINAPI ExtCreateRegion(const void *xform, DWORD count, const void *data);
IMPORT int WINAPI Polygon(HANDLE dc, const void *points, int count);
IMPORT int WINAPI PolylineTo(HANDLE dc, const void *points, int count);
IMPORT HANDLE WINAPI CreateEllipticRgnIndirect(const void *rect);
IMPORT HANDLE WINAPI CreatePolyPolygonRgn(const void *points, const void *counts, int count, int mode);
IMPORT HANDLE WINAPI CreatePolygonRgn(const void *points, int count, int mode);

static DWORD caught_code;
static DWORD caught_mem;
static DWORD call_args[3];
static DWORD call_kind;
static DWORD call_result;
static char *guarded_end;
static void *hdc;
static void *hbrush;
static const int pair[] = {3, 3};
static const int short_pair[] = {1, 3};

static int __cdecl on_bad(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught_code = record->code;
    if (record->params >= 2) {
        caught_mem = (DWORD)record->info[1];
    }
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void body(void) {
    switch (call_kind) {
    case 1: call_result = (DWORD)FrameRect((HANDLE)hdc, (const void *)call_args[0], (HANDLE)hbrush); break;
    case 2: call_result = (DWORD)InvertRect((HANDLE)hdc, (const void *)call_args[0]); break;
    case 3: call_result = (DWORD)CreateRectRgnIndirect((const void *)call_args[0]) != 0; break;
    case 4: call_result = (DWORD)RectVisible((HANDLE)hdc, (const void *)call_args[0]); break;
    case 5: call_result = (DWORD)ExtCreateRegion(NULL, 48, (const void *)call_args[0]) != 0; break;
    case 6: call_result = (DWORD)Polygon((HANDLE)hdc, (const void *)call_args[0], 3); break;
    case 7: call_result = (DWORD)PolylineTo((HANDLE)hdc, (const void *)call_args[0], 2); break;
    case 8: call_result = (DWORD)CreatePolygonRgn((const void *)call_args[0], 3, 2) != 0; break;
    case 9: call_result = (DWORD)CreateEllipticRgnIndirect((const void *)call_args[0]) != 0; break;
    case 10: call_result = (DWORD)CreatePolyPolygonRgn((const void *)call_args[0], pair, 1, 2) != 0; break;
    case 11: call_result = (DWORD)CreatePolyPolygonRgn((const void *)(guarded_end - 0x800), (const void *)call_args[0], 2, 2) != 0; break;
    case 12: call_result = (DWORD)CreatePolyPolygonRgn((const void *)call_args[0], short_pair, 2, 2) != 0; break;
    default: call_result = 0; break;
    }
}

static void measure(const char *name, DWORD kind, DWORD a0) {
    Registration frame;
    DWORD escaped;
    caught_code = 0;
    caught_mem = 0;
    call_kind = kind;
    call_args[0] = a0;
    SetLastError(0x1234u);
    put(name);
    escaped = attempt(&frame, on_bad, body);
    if (escaped) {
        line(" caught", caught_code);
        /* 違反の番地: 小さい値 (NULL・1 の野性) はそのまま、頁の中なら縁からの差で */
        if (caught_mem < 0x10000) {
            line(" mem", caught_mem);
        } else {
            line(" memoff", caught_mem - (DWORD)guarded_end);
        }
    } else {
        line(" ret", call_result);
        line(" error", GetLastError());
    }
}

void entry(void) {
    char *pages;
    DWORD old;
    void *bmp;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdibadptr: start\r\n");

    pages = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(pages + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    guarded_end = pages + 0x1000;

    hdc = CreateCompatibleDC(NULL);
    bmp = CreateCompatibleBitmap((HANDLE)hdc, 16, 16);
    SelectObject((HANDLE)hdc, (HANDLE)bmp);
    hbrush = GetStockObject(4);

    {
        /* 有効な矩形 [1,1,2,2] を pages + 0x40 に置く */
        DWORD *rc = (DWORD *)(pages + 0x40);
        rc[0] = 1; rc[1] = 1; rc[2] = 2; rc[3] = 2;
    }
    {
        /* ExtCreateRegion の対照 — RGNDATAHEADER (dwSize=32・iType=1・nCount=1・nRgnSize=16) + RECT */
        *(DWORD *)(pages + 0x500) = 32;
        *(DWORD *)(pages + 0x504) = 1;
        *(DWORD *)(pages + 0x508) = 1;
        *(DWORD *)(pages + 0x50c) = 16;
        *(DWORD *)(pages + 0x514) = 1;
        *(DWORD *)(pages + 0x518) = 1;
        *(DWORD *)(pages + 0x51c) = 3;
        *(DWORD *)(pages + 0x520) = 3;
        *(DWORD *)(pages + 0x524) = 1;
        *(DWORD *)(pages + 0x528) = 1;
        *(DWORD *)(pages + 0x52c) = 3;
        *(DWORD *)(pages + 0x530) = 3;
    }
    {
        /* 有効な点の列 (0,0) (10,0) (10,10) を pages + 0x800 に置く */
        DWORD *pt = (DWORD *)(pages + 0x800);
        pt[0] = 0; pt[1] = 0;
        pt[2] = 10; pt[3] = 0;
        pt[4] = 10; pt[5] = 10;
    }

    measure("framer.control", 1, (DWORD)(pages + 0x40));
    measure("framer.null", 1, 0);
    measure("framer.edge", 1, (DWORD)(guarded_end - 8));
    measure("framer.in_one", 1, 1);

    measure("invertr.control", 2, (DWORD)(pages + 0x40));
    measure("invertr.null", 2, 0);
    measure("invertr.edge", 2, (DWORD)(guarded_end - 8));
    measure("invertr.in_one", 2, 1);

    measure("crri.control", 3, (DWORD)(pages + 0x40));
    measure("crri.null", 3, 0);
    measure("crri.edge", 3, (DWORD)(guarded_end - 8));
    measure("crri.in_one", 3, 1);

    measure("rectvis.control", 4, (DWORD)(pages + 0x40));
    measure("rectvis.null", 4, 0);
    measure("rectvis.edge", 4, (DWORD)(guarded_end - 8));
    measure("rectvis.in_one", 4, 1);

    measure("extrgn.control", 5, (DWORD)(pages + 0x500));
    measure("extrgn.null", 5, 0);
    measure("extrgn.wild", 5, 1);
    measure("extrgn.edge", 5, (DWORD)(guarded_end - 4));

    measure("poly.control", 6, (DWORD)(pages + 0x800));
    measure("poly.pts_null", 6, 0);
    measure("poly.pts_wild", 6, 0xdead0000u);
    measure("poly.pts_edge", 6, (DWORD)(guarded_end - 4));

    measure("plto.control", 7, (DWORD)(pages + 0x800));
    measure("plto.pts_null", 7, 0);
    measure("plto.pts_wild", 7, 0xdead0000u);
    measure("plto.pts_edge", 7, (DWORD)(guarded_end - 4));

    measure("cprgn.control", 8, (DWORD)(pages + 0x800));
    measure("cprgn.pts_null", 8, 0);
    measure("cprgn.pts_wild", 8, 0xdead0000u);
    measure("cprgn.pts_edge", 8, (DWORD)(guarded_end - 4));

    measure("ceri.control", 9, (DWORD)(pages + 0x40));
    measure("ceri.null", 9, 0);
    measure("ceri.edge", 9, (DWORD)(guarded_end - 8));
    measure("ceri.in_one", 9, 1);

    measure("cpprgn.control", 10, (DWORD)(pages + 0x800));
    measure("cpprgn.pts_null", 10, 0);
    measure("cpprgn.pts_wild", 10, 0xdead0000u);
    measure("cpprgn.pts_edge", 10, (DWORD)(guarded_end - 4));
    measure("cpprgn.counts", 11, (DWORD)pair);
    measure("cpprgn.counts_null", 11, 0);
    measure("cpprgn.counts_wild", 11, 0xdead0000u);
    measure("cpprgn.counts_edge", 11, (DWORD)(guarded_end - 4));

    *(DWORD *)(guarded_end - 4) = 1;
    measure("cpprgn.counts_short_edge", 11, (DWORD)(guarded_end - 4));
    measure("cpprgn.short_pts_wild", 12, 0xdead0000u);
    measure("cpprgn.short_pts_edge", 12, (DWORD)(guarded_end - 4));

    put("gdibadptr: done\r\n");
    ExitProcess(42);
}
