/*
 * システムのフォント (ＭＳ ゴシック) を名前で作って選び、テキストの計測を測る。
 * フォントは登録しない — CreateFontIndirectA の名前の一致でシステムのフォントが載る。
 * 実機のフォントのファイルが要るので、偽のホストでは試験が実機のファイルを読んで備える。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *logfont);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, unsigned first, unsigned last, void *widths);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ obj);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HBITMAP WINAPI CreateDIBSection(HDC dc, const void *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT DWORD WINAPI GetGlyphOutlineA(HDC dc, UINT ch, UINT format, void *gm, DWORD size, void *buf, const void *mat);

/* ＭＳ ゴシック (cp932) */
static const char FACE[] = "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e";

static void measure(HDC dc, const char *tag, const char *text, int len) {
    int size[2];
    int ok;
    size[0] = -1;
    size[1] = -1;
    ok = GetTextExtentPoint32A(dc, text, len, size);
    put(tag);
    put(" w=");
    put_hex((DWORD)size[0]);
    put(" h=");
    put_hex((DWORD)size[1]);
    put(" ok=");
    put_hex((DWORD)ok);
    put("\r\n");
}

#define DW 64
#define DH 20

static BITMAPINFO256 binfo;

static void dwclear(DWORD *dp) {
    int i;
    for (i = 0; i < DW * DH; i++) {
        dp[i] = 0;
    }
}

static void dwdump(const char *tag, DWORD *dp) {
    int x;
    int y;
    put(tag);
    put("\r\n");
    for (y = 0; y < DH; y++) {
        for (x = 0; x < DW; x++) {
            DWORD px = dp[(DH - 1 - y) * DW + x] & 0xffffff;
            put(px ? "#" : ".");
        }
        put("\r\n");
    }
}

static HBITMAP makedib(DWORD **out) {
    int i;
    unsigned char *p = (unsigned char *)&binfo;
    for (i = 0; i < (int)sizeof(BITMAPINFO256); i++) {
        p[i] = 0;
    }
    binfo.header.size = sizeof(BITMAPINFOHEADER);
    binfo.header.width = DW;
    binfo.header.height = DH;
    binfo.header.planes = 1;
    binfo.header.bit_count = 32;
    binfo.header.compression = BI_RGB;
    return CreateDIBSection(NULL, &binfo, 0, (void **)out, NULL, 0);
}

void entry(void) {
    unsigned char logfont[60];
    HDC dc;
    HGDIOBJ font;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    /* 高さ -16 (最初の 4 バイト)、charset 0x80 (23 バイト目 — 斜体 16・下線 17・取り消し線 18 の後) */
    logfont[0] = 0xF0;
    logfont[1] = 0xFF;
    logfont[2] = 0xFF;
    logfont[3] = 0xFF;
    logfont[23] = 0x80;
    for (i = 0; FACE[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)FACE[i];
    }
    dc = CreateCompatibleDC(NULL);
    font = CreateFontIndirectA(logfont);
    line("font", font != NULL);
    if (!font) {
        put("gdifontsys: exit\r\n");
        ExitProcess(42);
    }
    SelectObject(dc, font);
    measure(dc, "hira", "\x82\xa0", 2);
    measure(dc, "kanji", "\x8a\xbf", 2);
    measure(dc, "abc", "abc", 3);
    measure(dc, "kata", "\xb6\xb7\xb8", 3);
    measure(dc, "mix", "a\x82\xa0" "b", 4);
    {
        unsigned char tm[53];
        int height;
        int ave;
        int max;
        for (i = 0; i < 53; i++) {
            tm[i] = 0;
        }
        if (GetTextMetricsA(dc, tm)) {
            height = tm[0] | (tm[1] << 8) | (tm[2] << 16) | ((int)tm[3] << 24);
            ave = tm[20] | (tm[21] << 8) | (tm[22] << 16) | ((int)tm[23] << 24);
            max = tm[24] | (tm[25] << 8) | (tm[26] << 16) | ((int)tm[27] << 24);
            line("tm.height", (DWORD)height);
            line("tm.ave", (DWORD)ave);
            line("tm.max", (DWORD)max);
        }
    }
    {
        int widths[1];
        widths[0] = -1;
        if (GetCharWidth32A(dc, 0x82a0u, 0x82a0u, widths)) {
            line("cw.hira", (DWORD)widths[0]);
        }
        widths[0] = -1;
        if (GetCharWidth32A(dc, 0x88bfu, 0x88bfu, widths)) {
            line("cw.kanji", (DWORD)widths[0]);
        }
    }
    {
        DWORD *dp;
        HBITMAP bm = makedib(&dp);
        HDC md = CreateCompatibleDC(NULL);
        SelectObject(md, bm);
        SelectObject(md, font);
        SetTextColor(md, RGB(255, 255, 255));
        SetBkMode(md, 1);
        SetTextAlign(md, 0);
        dwclear(dp);
        TextOutA(md, 0, 0, "\x82\xA0" "A\x88\xA4\xB1", 6);
        dwdump("d.mix:\r\n", dp);
        dwclear(dp);
        SetTextAlign(md, 24);
        TextOutA(md, 0, 16, "\x82\xA0" "A", 3);
        dwdump("d.base:\r\n", dp);
        SetTextAlign(md, 0);
        {
            unsigned char boldfont[60];
            HGDIOBJ bf;
            int j;
            for (j = 0; j < 60; j++) {
                boldfont[j] = logfont[j];
            }
            boldfont[16] = 0xBC;
            boldfont[17] = 0x02;
            bf = CreateFontIndirectA(boldfont);
            if (bf) {
                SelectObject(md, bf);
                dwclear(dp);
                TextOutA(md, 0, 0, "A\x82\xA0", 3);
                dwdump("d.bold:\r\n", dp);
                SelectObject(md, font);
                DeleteObject(bf);
            }
        }
        {
            unsigned char posfont[60];
            HGDIOBJ pf;
            int j;
            for (j = 0; j < 60; j++) {
                posfont[j] = logfont[j];
            }
            posfont[0] = 16;
            posfont[1] = 0;
            posfont[2] = 0;
            posfont[3] = 0;
            pf = CreateFontIndirectA(posfont);
            if (pf) {
                SelectObject(md, pf);
                dwclear(dp);
                TextOutA(md, 0, 0, "\x82\xA0" "A", 3);
                dwdump("d.pos:\r\n", dp);
                SelectObject(md, font);
                DeleteObject(pf);
            }
        }
        DeleteObject(bm);
        DeleteDC(md);
    }
    {
        /* GetGlyphOutlineA: 打ち込みの大きさの黒い箱と原点。mat は単位行列 (fixed 2.16 と 1) */
        unsigned char mat[16];
        unsigned char gm[20];
        for (i = 0; i < 16; i++) {
            mat[i] = 0;
        }
        mat[2] = 1;
        mat[14] = 1;
        {
            DWORD need;
            for (i = 0; i < 20; i++) {
                gm[i] = 0;
            }
            need = GetGlyphOutlineA(dc, 0x82a0u, 1, gm, 0, NULL, mat);
            line("ggo.hira.need", need);
            line("ggo.hira.bx", (DWORD)(gm[0] | (gm[1] << 8)));
            line("ggo.hira.by", (DWORD)(gm[4] | (gm[5] << 8)));
            line("ggo.hira.ox", (DWORD)(gm[8] | (gm[9] << 8)));
            line("ggo.hira.oy", (DWORD)(gm[12] | (gm[13] << 8)));
        }
        {
            DWORD need;
            for (i = 0; i < 20; i++) {
                gm[i] = 0;
            }
            need = GetGlyphOutlineA(dc, 'A', 1, gm, 0, NULL, mat);
            line("ggo.capa.need", need);
            line("ggo.capa.bx", (DWORD)(gm[0] | (gm[1] << 8)));
            line("ggo.capa.oy", (DWORD)(gm[12] | (gm[13] << 8)));
        }
        {
            DWORD need;
            for (i = 0; i < 20; i++) {
                gm[i] = 0;
            }
            need = GetGlyphOutlineA(dc, 0xb1u, 1, gm, 0, NULL, mat);
            line("ggo.hkata.need", need);
            line("ggo.hkata.bx", (DWORD)(gm[0] | (gm[1] << 8)));
            line("ggo.hkata.oy", (DWORD)(gm[12] | (gm[13] << 8)));
        }
        {
            DWORD need;
            for (i = 0; i < 20; i++) {
                gm[i] = 0;
            }
            need = GetGlyphOutlineA(dc, 0x82c1u, 1, gm, 0, NULL, mat);
            line("ggo.xtu.need", need);
            line("ggo.xtu.bx", (DWORD)(gm[0] | (gm[1] << 8)));
            line("ggo.xtu.by", (DWORD)(gm[4] | (gm[5] << 8)));
            line("ggo.xtu.ox", (DWORD)(gm[8] | (gm[9] << 8)));
            line("ggo.xtu.oy", (DWORD)(gm[12] | (gm[13] << 8)));
        }
    }
    {
        /* 既定の System フォント (何も選ばない): 全角は MS Gothic の ppem16 の打ち込み */
        DWORD *dp;
        HBITMAP bm = makedib(&dp);
        HDC sd = CreateCompatibleDC(NULL);
        SelectObject(sd, bm);
        SetTextColor(sd, RGB(255, 255, 255));
        SetBkMode(sd, 1);
        SetTextAlign(sd, 0);
        measure(sd, "sys.hira", "\x82\xa0", 2);
        measure(sd, "sys.mix", "a\x82\xa0" "b", 4);
        measure(sd, "sys.kanji", "\x8a\xbf", 2);
        dwclear(dp);
        TextOutA(sd, 0, 0, "\x82\xa0", 2);
        dwdump("sys.d.hira:\r\n", dp);
        dwclear(dp);
        TextOutA(sd, 0, 0, "\x8a\xbf", 2);
        dwdump("sys.d.kanji:\r\n", dp);
        dwclear(dp);
        TextOutA(sd, 0, 0, "a\x82\xa0" "b", 4);
        dwdump("sys.d.mix:\r\n", dp);
        DeleteObject(bm);
        DeleteDC(sd);
    }
    DeleteObject(font);
    DeleteDC(dc);
    put("gdifontsys: exit\r\n");
    ExitProcess(42);
}
