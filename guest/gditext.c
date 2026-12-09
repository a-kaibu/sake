/*
 * GDI のテキストの計測まわり: SetTextAlign/GetTextAlign・GetTextMetricsA・GetTextExtentPoint32A・
 * SetPaletteEntries・GetCurrentObject を測る。文字の幅は描かずに測るだけ。
 */
#include "out.h"
#include "gdi.h"

IMPORT unsigned WINAPI SetTextAlign(HDC dc, unsigned align);
IMPORT unsigned WINAPI GetTextAlign(HDC dc);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT unsigned WINAPI SetPaletteEntries(HGDIOBJ pal, unsigned first, unsigned count, const void *entries);
IMPORT unsigned WINAPI GetPaletteEntries(HGDIOBJ pal, unsigned first, unsigned count, void *entries);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, unsigned type);
IMPORT HGDIOBJ WINAPI CreatePalette(const void *pal);
IMPORT HGDIOBJ WINAPI GetStockObject(int what);
IMPORT int WINAPI GetTextCharacterExtra(HDC dc);
IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *face);
IMPORT int WINAPI GetArcDirection(HDC dc);
IMPORT int WINAPI SetArcDirection(HDC dc, int dir);
IMPORT BOOL WINAPI PolyPolygon(HDC dc, const void *points, const void *counts, int npoly);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *prev);
IMPORT HBITMAP WINAPI CreateDIBSection(HDC dc, const void *info, unsigned usage, void **bits, void *section, DWORD offset);
IMPORT HBITMAP WINAPI CreateBitmap(int w, int h, unsigned planes, unsigned bits, const void *data);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, void *pos);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, unsigned first, unsigned last, void *widths);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, unsigned first, unsigned last, void *abc);
IMPORT BOOL WINAPI GetTextExtentExPointA(HDC dc, const char *text, int len, int maxwidth, int *fit, int *partial, void *size);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int level);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI GetTextColor(HDC dc);

static void showtm(HDC dc, const char *tag) {
    static DWORD tm[16];
    LONG *v = (LONG *)tm;
    unsigned char *bytes = (unsigned char *)tm;
    int i;
    BOOL ok;
    for (i = 0; i < 64; i++) bytes[i] = 0xaa;
    ok = GetTextMetricsA(dc, tm);
    put(tag);
    put(" ");
    put_hex((DWORD)ok);
    /* tmHeight tmAscent tmDescent tmInternalLeading tmExternalLeading tmAveCharWidth tmMaxCharWidth tmWeight */
    put_hex((DWORD)v[0]);
    put_hex((DWORD)v[1]);
    put_hex((DWORD)v[2]);
    put_hex((DWORD)v[3]);
    put_hex((DWORD)v[4]);
    put_hex((DWORD)v[5]);
    put_hex((DWORD)v[6]);
    put_hex((DWORD)v[7]);
    put(" tm.bytes");
    for (i = 44; i < 60; i++) put_hex((DWORD)bytes[i]);
    put("\r\n");
}

static void extent(HDC dc, const char *tag, const char *text, int len) {
    DWORD sz[2];
    BOOL ok = GetTextExtentPoint32A(dc, text, len, sz);
    put(tag);
    put(" ");
    put_hex((DWORD)ok);
    put_hex(sz[0]);
    put_hex(sz[1]);
    put("\r\n");
}

int WINAPI entry(void) {
    HDC dc;
    unsigned prev;
    static unsigned char pal[8 + 1024];
    static unsigned char ent[16];
    DWORD *palhead = (DWORD *)pal;
    HGDIOBJ hp;
    unsigned got;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("gditext: start", 1);
    dc = CreateCompatibleDC(NULL);

    /* TextAlign: 既定と往復 */
    line("align.default", (DWORD)GetTextAlign(dc));
    prev = SetTextAlign(dc, 6); /* TA_CENTER | TA_BOTTOM */
    line("align.prev", (DWORD)prev);
    line("align.now", (DWORD)GetTextAlign(dc));
    prev = SetTextAlign(dc, 2 | 16); /* TA_RIGHT | TA_BASELINE */
    line("align.prev2", (DWORD)prev);
    line("align.now2", (DWORD)GetTextAlign(dc));
    prev = SetTextAlign(dc, 1); /* TA_UPDATECP 単独 — くっつくか */
    line("align.ucp", (DWORD)GetTextAlign(dc));
    line("align.null", (DWORD)SetTextAlign(NULL, 0));
    line("align.nullget", (DWORD)GetTextAlign(NULL));

    /* TextMetrics: 既定のフォント */
    showtm(dc, "tm.default");
    line("tm.null", (DWORD)GetTextMetricsA(NULL, ent));

    /* Extent: 既定のフォントで ASCII を測る */
    extent(dc, "ext.A", "A", 1);
    extent(dc, "ext.i", "i", 1);
    extent(dc, "ext.W", "W", 1);
    extent(dc, "ext.space", " ", 1);
    extent(dc, "ext.AAA", "AAA", 3);
    extent(dc, "ext.hello", "Hello, world!", 13);
    extent(dc, "ext.num", "0123456789", 10);
    extent(dc, "ext.all", "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz", 52);
    extent(dc, "ext.empty", "", 0);
    extent(dc, "ext.len", "ABC", 2);
    /* ASCII の表示可能な全文字を1文字ずつ測る */
    {
        int c;
        char one[2];
        DWORD sz[2];
        one[1] = 0;
        put("widths");
        for (c = 32; c < 127; c++) {
            one[0] = (char)c;
            GetTextExtentPoint32A(dc, one, 1, sz);
            put_hex(sz[0]);
        }
        put("\r\n");
    }
    /* cp932 の文字の幅: 2 バイト文字が一律か、半角カナはいくつか */
    {
        static const unsigned char samples[][2] = {
            {0x82, 0xA0}, /* あ */
            {0x88, 0xEA}, /* 亜 */
            {0x83, 0x60}, /* fullwidth Ａ */
            {0x81, 0x40}, /* fullwidth space */
            {0xE5, 0xEB}, /* 麒 */
            {0x98, 0x40}, /* 変わった lead */
        };
        static const unsigned char half[] = {0xB1, 0xA6, 0xB6, 0x8E, 0xFF};
        DWORD sz[2];
        int i;
        char one82[2];
        char a82a0[4];
        one82[0] = (char)0x82;
        one82[1] = 0;
        a82a0[0] = 'A';
        a82a0[1] = (char)0x82;
        a82a0[2] = (char)0xA0;
        a82a0[3] = 0;
        put("mbw");
        for (i = 0; i < 6; i++) {
            GetTextExtentPoint32A(dc, (const char *)samples[i], 2, sz);
            put_hex(sz[0]);
        }
        for (i = 0; i < 5; i++) {
            char one[2];
            one[0] = (char)half[i];
            one[1] = 0;
            GetTextExtentPoint32A(dc, one, 1, sz);
            put_hex(sz[0]);
        }
        /* lead byte 単独と、ASCII+2バイトの合成で足し算になるか */
        GetTextExtentPoint32A(dc, one82, 1, sz);
        put_hex(sz[0]);
        GetTextExtentPoint32A(dc, a82a0, 3, sz);
        put_hex(sz[0]);
        /* 0x80 から 0xFF までの単バイトの幅を全部測る */
        put("hi");
        for (i = 0x80; i < 0x100; i++) {
            char one[2];
            one[0] = (char)i;
            one[1] = 0;
            GetTextExtentPoint32A(dc, one, 1, sz);
            put_hex(sz[0]);
        }
        put("\r\n");
    }
    line("ext.null", (DWORD)GetTextExtentPoint32A(NULL, "A", 1, ent));

    /* SetPaletteEntries / GetCurrentObject */
    (void)palhead;
    pal[0] = 0x00; pal[1] = 0x03; /* version 0x300 */
    pal[2] = 3; pal[3] = 0; /* 3 entries */
    pal[4] = 10; pal[5] = 20; pal[6] = 30; pal[7] = 0;
    pal[8] = 40; pal[9] = 50; pal[10] = 60; pal[11] = 0;
    pal[12] = 70; pal[13] = 80; pal[14] = 90; pal[15] = 0;
    hp = CreatePalette(pal);
    line("pal", (DWORD)(hp != 0));
    ent[0] = 1; ent[1] = 2; ent[2] = 3; ent[3] = 0;
    ent[4] = 4; ent[5] = 5; ent[6] = 6; ent[7] = 0;
    line("spe", (DWORD)SetPaletteEntries(hp, 0, 2, ent));
    got = GetPaletteEntries(hp, 0, 3, ent);
    line("gpe", (DWORD)got);
    put_hex(ent[0]); put_hex(ent[1]); put_hex(ent[2]); put_hex(ent[4]); put_hex(ent[5]); put_hex(ent[6]);
    put("\r\n");
    line("spe.over", (DWORD)SetPaletteEntries(hp, 2, 5, ent));
    line("spe.null", (DWORD)SetPaletteEntries(NULL, 0, 1, ent));

    /* GetCurrentObject: 選んでいるものを返す */
    line("gco.pen", (DWORD)(GetCurrentObject(dc, 1) != 0));
    line("gco.brush", (DWORD)(GetCurrentObject(dc, 2) != 0));
    line("gco.font", (DWORD)(GetCurrentObject(dc, 6) != 0));
    line("gco.bitmap", (DWORD)(GetCurrentObject(dc, 7) != 0));
    line("gco.pal4", (DWORD)(GetCurrentObject(dc, 4) != 0));
    line("gco.pal5", (DWORD)(GetCurrentObject(dc, 5) != 0));
    line("gco.region", (DWORD)(GetCurrentObject(dc, 8) != 0));
    line("gco.null", (DWORD)GetCurrentObject(NULL, 1));
    line("gco.bad", (DWORD)(GetCurrentObject(dc, 99) != 0));

    /* GetCharWidth32A: ASCII と半角カナの幅 */
    {
        static DWORD cw[8];
        static DWORD abc[24];
        int fit;
        static int partial[16];
        DWORD sz[2];
        BOOL ok = GetCharWidth32A(dc, 'A', 'C', cw);
        line("cw.ABC", (DWORD)ok);
        put_hex(cw[0]); put_hex(cw[1]); put_hex(cw[2]);
        put("\r\n");
        ok = GetCharWidth32A(dc, 0xB1, 0xB2, cw);
        line("cw.kana", (DWORD)ok);
        put_hex(cw[0]); put_hex(cw[1]);
        put("\r\n");
        /* 2 バイトの範囲はどうなる */
        ok = GetCharWidth32A(dc, 0x82A0, 0x82A0, cw);
        line("cw.dbl", (DWORD)ok);
        put_hex(cw[0]);
        put("\r\n");
        line("cw.null", (DWORD)GetCharWidth32A(NULL, 'A', 'C', cw));
        /* ABC 幅 */
        ok = GetCharABCWidthsA(dc, 'A', 'B', abc);
        line("abc.AB", (DWORD)ok);
        put_hex(abc[0]); put_hex(abc[1]); put_hex(abc[2]);
        put_hex(abc[3]); put_hex(abc[4]); put_hex(abc[5]);
        put("\r\n");
        line("abc.null", (DWORD)GetCharABCWidthsA(NULL, 'A', 'B', abc));
        /* ExtentEx: 最大幅に収まる文字数と累積幅 */
        fit = -1;
        ok = GetTextExtentExPointA(dc, "Hello, world!", 13, 40, &fit, partial, sz);
        line("ex.40", (DWORD)ok);
        line("ex.40fit", (DWORD)fit);
        line("ex.40sz", sz[0]);
        line("ex.40szh", sz[1]);
        put("\r\n");
        put("ex.part");
        for (fit = 0; fit < 13; fit++) put_hex((DWORD)partial[fit]);
        put("\r\n");
        fit = -1;
        ok = GetTextExtentExPointA(dc, "Hello, world!", 13, 2000, &fit, partial, sz);
        line("ex.wide", (DWORD)ok);
        line("ex.widefit", (DWORD)fit);
        put("\r\n");
        fit = -1;
        ok = GetTextExtentExPointA(dc, "Hello, world!", 13, 0, &fit, partial, sz);
        line("ex.zero", (DWORD)ok);
        line("ex.zerofit", (DWORD)fit);
        put("\r\n");
        line("ex.nullfit", (DWORD)GetTextExtentExPointA(dc, "Hello", 5, 40, NULL, partial, sz));
        line("ex.nullpart", (DWORD)GetTextExtentExPointA(dc, "Hello", 5, 40, &fit, NULL, sz));
        line("ex.nullsize", (DWORD)GetTextExtentExPointA(dc, "Hello", 5, 40, &fit, partial, NULL));
        line("ex.nulldc", (DWORD)GetTextExtentExPointA(NULL, "Hello", 5, 40, &fit, partial, sz));
        /* ExtentEx の DBCS: fit と lpDx はバイト単位で、2 バイト文字の両バイトに同じ累積幅 */
        {
            static const char dbcs[] = {'A', (char)0x82, (char)0xa0, 'B'};
            int j;
            for (j = 0; j < 8; j++) partial[j] = -1;
            fit = -1;
            ok = GetTextExtentExPointA(dc, dbcs, 4, 32, &fit, partial, sz);
            line("exdb.32", (DWORD)ok);
            line("exdb.32fit", (DWORD)fit);
            line("exdb.32sz", sz[0]);
            put("exdb.32part");
            for (j = 0; j < 5; j++) put_hex((DWORD)partial[j]);
            put("\r\n");
            for (j = 0; j < 8; j++) partial[j] = -1;
            ok = GetTextExtentExPointA(dc, dbcs, 4, 0, NULL, partial, sz);
            line("exdb.nullfit", (DWORD)ok);
            line("exdb.nullsz", sz[0]);
            put("exdb.nullpart");
            for (j = 0; j < 5; j++) put_hex((DWORD)partial[j]);
            put("\r\n");
        }
    }
    /* TextCharacterExtra: 既定と往復と幅への影響 */
    line("tce.default", (DWORD)GetTextCharacterExtra(dc));
    line("tce.prev", (DWORD)SetTextCharacterExtra(dc, 3));
    line("tce.now", (DWORD)GetTextCharacterExtra(dc));
    extent(dc, "ext.spacing", "AAA", 3);
    line("tce.neg", (DWORD)SetTextCharacterExtra(dc, -1));
    extent(dc, "ext.negsp", "AAA", 3);
    line("tce.back", (DWORD)SetTextCharacterExtra(dc, 0));
    line("tce.null", (DWORD)SetTextCharacterExtra(NULL, 2));
    line("tce.nullget", (DWORD)GetTextCharacterExtra(NULL));

    /* GetTextFaceA: 既定のフォントの名前 */
    {
        static char face[80];
        int got;
        int i;
        for (i = 0; i < 80; i++) face[i] = 0x55;
        got = GetTextFaceA(dc, 80, face);
        line("face.len", (DWORD)got);
        put("face:");
        put(face);
        put("\r\n");
        for (i = 0; i < 80; i++) face[i] = 0x55;
        got = GetTextFaceA(dc, 4, face);
        line("face.short", (DWORD)got);
        face[79] = 0;
        put("face4:");
        face[4] = 0;
        put(face);
        put("\r\n");
        line("face.null", (DWORD)GetTextFaceA(NULL, 80, face));
    }

    /* ArcDirection: 既定と往復 */
    line("ad.default", (DWORD)GetArcDirection(dc));
    line("ad.prev", (DWORD)SetArcDirection(dc, 2));
    line("ad.now", (DWORD)GetArcDirection(dc));
    line("ad.bad", (DWORD)SetArcDirection(dc, 99));
    line("ad.nownow", (DWORD)GetArcDirection(dc));
    line("ad.null", (DWORD)SetArcDirection(NULL, 1));

    /* PolyPolygon: 2 つの三角形を1度に */
    {
        static LONG pts[12];
        static LONG counts[2];
        HBITMAP bmp;
        HDC md;
        DWORD *dp;
        BYTE *bits;
        int x;
        int y;
        pts[0] = 2; pts[1] = 2; pts[2] = 8; pts[3] = 2; pts[4] = 5; pts[5] = 8;
        pts[6] = 12; pts[7] = 2; pts[8] = 18; pts[9] = 2; pts[10] = 15; pts[11] = 8;
        counts[0] = 3;
        counts[1] = 3;
        bmp = CreateBitmap(24, 12, 1, 1, NULL);
        md = CreateCompatibleDC(NULL);
        SelectObject(md, bmp);
        SelectObject(md, GetStockObject(6)); /* WHITE_PEN */
        SelectObject(md, GetStockObject(0)); /* WHITE_BRUSH */
        line("pp", (DWORD)PolyPolygon(md, pts, counts, 2));
        /* 1bpp のダンプ: 各行をビットで読む代わりに GetPixel で */
        for (y = 0; y < 12; y++) {
            put("pr");
            for (x = 0; x < 24; x++) {
                put(GetPixel(md, x, y) ? "#" : ".");
            }
            put("\r\n");
        }
        /* PolylineTo: 位置を更新するか */
        MoveToEx(md, 2, 10, NULL);
        pts[0] = 6; pts[1] = 10; pts[2] = 10; pts[3] = 11;
        line("plt", (DWORD)PolylineTo(md, pts, 2));
        {
            DWORD pos[2];
            GetCurrentPositionEx(md, pos);
            line("plt.pos", pos[0]);
            line("plt.posy", pos[1]);
        }
        line("pp.null", (DWORD)PolyPolygon(NULL, pts, counts, 2));
        line("plt.null", (DWORD)PolylineTo(NULL, pts, 2));

        /* SaveDC/RestoreDC: 深さと戻り値、属性の保存 */
        line("sv.null", (DWORD)SaveDC(NULL));
        SetTextColor(md, 0x00FF0000);
        line("sv.first", (DWORD)SaveDC(md));
        SetTextColor(md, 0x0000FF00);
        SetTextAlign(md, 6);
        line("sv.second", (DWORD)SaveDC(md));
        SetTextColor(md, 0x000000FF);
        line("sv.color", (DWORD)GetTextColor(md));
        line("rs.back", (DWORD)RestoreDC(md, -1));
        line("rs.color", (DWORD)GetTextColor(md));
        line("rs.align", (DWORD)GetTextAlign(md));
        line("rs.abs", (DWORD)RestoreDC(md, 1));
        line("rs.color2", (DWORD)GetTextColor(md));
        line("rs.align2", (DWORD)GetTextAlign(md));
        line("rs.gone", (DWORD)RestoreDC(md, 99));
        line("rs.zero", (DWORD)RestoreDC(md, 0));
        line("rs.null", (DWORD)RestoreDC(NULL, -1));
        line("sv.again", (DWORD)SaveDC(md));
        RestoreDC(md, -1);
        (void)dp;
        (void)bits;
    }
    line("gditext: end", 1);
    return 42;
}
