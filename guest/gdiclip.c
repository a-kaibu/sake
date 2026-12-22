/*
 * GDI の領域まわりの残り: ExtCreateRegion・PtVisible・RectVisible・OffsetClipRgn・ExcludeClipRect を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT void *WINAPI CreateCompatibleBitmap(HDC dc, int w, int h);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT HGDIOBJ WINAPI ExtCreateRegion(const void *xform, DWORD count, const void *data);
IMPORT DWORD WINAPI GetRegionData(HGDIOBJ rgn, DWORD count, void *data);
IMPORT BOOL WINAPI PtInRegion(HGDIOBJ rgn, int x, int y);
IMPORT BOOL WINAPI PtVisible(HDC dc, int x, int y);
IMPORT BOOL WINAPI RectVisible(HDC dc, const void *rect);
IMPORT int WINAPI OffsetClipRgn(HDC dc, int x, int y);
IMPORT int WINAPI ExcludeClipRect(HDC dc, int l, int t, int r, int b);
IMPORT int WINAPI SelectClipRgn(HDC dc, HGDIOBJ rgn);
IMPORT int WINAPI GetClipRgn(HDC dc, HGDIOBJ rgn);
IMPORT int WINAPI GetRgnBox(HGDIOBJ rgn, void *rect);
IMPORT int WINAPI GetClipBox(HDC dc, void *rect);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD e);

static void show(const char *tag, LONG *rc) {
    int i;
    put(tag);
    put(" ");
    for (i = 0; i < 4; i++) {
        put_hex((DWORD)rc[i]);
    }
    put("\r\n");
}

int WINAPI entry(void) {
    static DWORD buf[64];
    static LONG rc[4];
    HDC dc;
    HGDIOBJ r1;
    HGDIOBJ r2;
    HGDIOBJ clip;
    DWORD need;
    DWORD i;
    int ret;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("gdiclip: start", 1);

    /* ExtCreateRegion: 矩形の領域をデータにして、それから作り直す */
    r1 = CreateRectRgn(3, 4, 7, 9);
    need = GetRegionData(r1, sizeof(buf), buf);
    line("need", need);
    r2 = ExtCreateRegion(NULL, need, buf);
    line("ext", (DWORD)(r2 != 0));
    ret = GetRgnBox(r2, rc);
    line("box.type", (DWORD)ret);
    show("box", rc);
    line("pt.in", (DWORD)PtInRegion(r2, 5, 5));
    line("pt.out", (DWORD)PtInRegion(r2, 2, 5));
    /* 数が足りない・0・NULL */
    line("ext.short", (DWORD)(ExtCreateRegion(NULL, need - 1, buf) != 0));
    line("ext.zero", (DWORD)(ExtCreateRegion(NULL, 0, buf) != 0));
    line("ext.null", (DWORD)(ExtCreateRegion(NULL, need, NULL) != 0));
    /* xform を渡す (単位行列でないもの) — 中身は見ない */
    {
        static DWORD xf[6];
        xf[0] = 0x3f800000u; /* 1.0f */
        xf[3] = 0x3f800000u;
        line("ext.xform", (DWORD)(ExtCreateRegion(xf, need, buf) != 0));
    }

    /* 失敗の呼び出しの最後のエラー — 実機は数の足りない・0・NULL を ERROR_INVALID_PARAMETER で返す */
    SetLastError(0);
    ExtCreateRegion(NULL, need - 1, buf);
    line("err.short", GetLastError());
    SetLastError(0);
    ExtCreateRegion(NULL, 0, buf);
    line("err.zero", GetLastError());
    SetLastError(0);
    ExtCreateRegion(NULL, need, NULL);
    line("err.null", GetLastError());
    SetLastError(0);
    r2 = ExtCreateRegion(NULL, need, buf);
    line("err.good", GetLastError());

    /* PtVisible / RectVisible: 切り抜きが無ければ全部見える */
    dc = CreateCompatibleDC(NULL);
    line("vis.no.clip", (DWORD)PtVisible(dc, 100, 100));
    line("vis.neg", (DWORD)PtVisible(dc, -5, -5));
    {
        static LONG whole[4];
        whole[0] = 0;
        whole[1] = 0;
        whole[2] = 1000;
        whole[3] = 1000;
        line("rvis.no.clip", (DWORD)RectVisible(dc, whole));
    }

    /* 切り抜きを設定して見えるかどうか */
    clip = CreateRectRgn(10, 10, 20, 20);
    ret = SelectClipRgn(dc, clip);
    line("select", (DWORD)ret);
    line("vis.in", (DWORD)PtVisible(dc, 15, 15));
    line("vis.edge.l", (DWORD)PtVisible(dc, 10, 10));
    line("vis.edge.r", (DWORD)PtVisible(dc, 20, 20));
    line("vis.out", (DWORD)PtVisible(dc, 5, 15));
    {
        static LONG rinside[4];
        static LONG rpart[4];
        static LONG rout[4];
        rinside[0] = 12; rinside[1] = 12; rinside[2] = 15; rinside[3] = 15;
        rpart[0] = 5; rpart[1] = 12; rpart[2] = 15; rpart[3] = 15;
        rout[0] = 0; rout[1] = 0; rout[2] = 5; rout[3] = 5;
        line("rvis.in", (DWORD)RectVisible(dc, rinside));
        line("rvis.part", (DWORD)RectVisible(dc, rpart));
        line("rvis.out", (DWORD)RectVisible(dc, rout));
        line("rvis.null", (DWORD)RectVisible(dc, NULL));
    }

    /* OffsetClipRgn: 切り抜きをずらす */
    ret = OffsetClipRgn(dc, 100, 50);
    line("offset", (DWORD)ret);
    line("vis.moved", (DWORD)PtVisible(dc, 115, 65));
    line("vis.orig", (DWORD)PtVisible(dc, 15, 15));
    ret = GetClipBox(dc, rc);
    line("cb.type", (DWORD)ret);
    show("cb", rc);

    /* ExcludeClipRect: 矩形を抜く */
    ret = ExcludeClipRect(dc, 112, 62, 116, 66);
    line("exclude", (DWORD)ret);
    line("vis.excluded", (DWORD)PtVisible(dc, 114, 64));
    line("vis.remains", (DWORD)PtVisible(dc, 111, 61));
    ret = GetClipBox(dc, rc);
    line("cb2.type", (DWORD)ret);
    show("cb2", rc);

    /* ビットマップを選んだ DC — 面の範囲に左右されるか */
    {
        HDC dc2 = CreateCompatibleDC(NULL);
        HBITMAP bmp = CreateCompatibleBitmap(dc2, 50, 50);
        HGDIOBJ clip2;
        SelectObject(dc2, bmp);
        line("bmp.vis.far", (DWORD)PtVisible(dc2, 100, 100));
        line("bmp.vis.in", (DWORD)PtVisible(dc2, 30, 30));
        line("bmp.vis.edge", (DWORD)PtVisible(dc2, 49, 49));
        line("bmp.vis.out", (DWORD)PtVisible(dc2, 50, 50));
        line("bmp.vis.neg", (DWORD)PtVisible(dc2, -1, 30));
        clip2 = CreateRectRgn(10, 10, 20, 20);
        SelectClipRgn(dc2, clip2);
        line("bmp.cvis.in", (DWORD)PtVisible(dc2, 15, 15));
        line("bmp.cvis.edge.l", (DWORD)PtVisible(dc2, 10, 10));
        line("bmp.cvis.edge.r", (DWORD)PtVisible(dc2, 19, 19));
        line("bmp.cvis.excl.r", (DWORD)PtVisible(dc2, 20, 20));
        line("bmp.cvis.out", (DWORD)PtVisible(dc2, 5, 15));
        {
            static LONG rin[4];
            static LONG rpart[4];
            static LONG rout[4];
            static LONG rbig[4];
            rin[0] = 12; rin[1] = 12; rin[2] = 15; rin[3] = 15;
            rpart[0] = 5; rpart[1] = 12; rpart[2] = 15; rpart[3] = 15;
            rout[0] = 0; rout[1] = 0; rout[2] = 5; rout[3] = 5;
            rbig[0] = -100; rbig[1] = -100; rbig[2] = 200; rbig[3] = 200;
            line("bmp.rvis.in", (DWORD)RectVisible(dc2, rin));
            line("bmp.rvis.part", (DWORD)RectVisible(dc2, rpart));
            line("bmp.rvis.out", (DWORD)RectVisible(dc2, rout));
            line("bmp.rvis.big", (DWORD)RectVisible(dc2, rbig));
        }
        line("bmp.offset", (DWORD)OffsetClipRgn(dc2, 5, 5));
        line("bmp.vis.moved", (DWORD)PtVisible(dc2, 20, 20));
        line("bmp.vis.orig", (DWORD)PtVisible(dc2, 15, 15));
        line("bmp.exclude", (DWORD)ExcludeClipRect(dc2, 17, 17, 23, 23));
        line("bmp.vis.excluded", (DWORD)PtVisible(dc2, 18, 18));
        line("bmp.vis.remains", (DWORD)PtVisible(dc2, 16, 16));
        {
            HGDIOBJ dump = CreateRectRgn(0, 0, 1, 1);
            int rr = GetClipRgn(dc2, dump);
            LONG rc2[4];
            line("getclip", (DWORD)rr);
            rr = GetRgnBox(dump, rc2);
            line("cdump.type", (DWORD)rr);
            show("cdump", rc2);
        }
    }

    /* NULL の DC */
    line("null.vis", (DWORD)PtVisible(NULL, 0, 0));
    line("null.rvis", (DWORD)RectVisible(NULL, rc));
    line("null.offset", (DWORD)OffsetClipRgn(NULL, 1, 1));
    line("null.exclude", (DWORD)ExcludeClipRect(NULL, 0, 0, 1, 1));

    /* 値を使い回さないよう */
    for (i = 0; i < 64; i++) {
        buf[i] ^= (DWORD)i;
    }

    line("gdiclip: end", 1);
    return 42;
}
