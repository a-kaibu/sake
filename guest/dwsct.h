/*
 * 一つの面の全ての字の、AnalyzeScript の用字系の番号と字の形の印。取り込む側が PLANE (面の番号) と BEFORE (字の前に置く字、無ければ 0) と
 * NAME (ゲストの名前) を決める。
 *
 * 単独の値 (BEFORE が 0) と a の後の値から、共通の字かを見分ける。sake の表 (sake-dwrite-core の build/dwscripts.rs) はこの出力から作る。
 * 面 4〜13 と 15、16 はどの字も用字系 0 (実機で測った) なので、ゲストは無い。
 */
#include "dwscript.h"

/* 字の値 (用字系の番号と字の形の印) の続く範囲を書く。 */
static unsigned short kept[65536];
static unsigned char kept_shapes[65536];
static void ranges(const char *name) {
    DWORD c, first = 0, last = 0;
    add("table ");
    add(name);
    flush();
    for (c = 0; c <= 65536; c++) {
        DWORD value = c < 65536 ? (DWORD)kept[c] << 8 | kept_shapes[c] : 0xFFFFFFFFu;
        if (c == 0) {
            last = value;
        } else if (value != last) {
            add_hex(((DWORD)PLANE << 16) + first, 6);
            add("-");
            add_hex(((DWORD)PLANE << 16) + c - 1, 6);
            add("=");
            add_number(last >> 8);
            add("/");
            add_number(last & 0xFF);
            add(" ");
            if (at > 200) {
                flush();
            }
            first = c;
            last = value;
        }
    }
    flush();
}
/* 面の字を 1024 ずつ、改行で区切って一つの文章にして分析する。 */
static void sweep(void) {
    static WCHAR s[4096];
    DWORD c, i, n;
    for (c = 0; c < 0x10000; c += 1024) {
        DWORD start[1024];
        n = 0;
        for (i = 0; i < 1024; i++) {
            DWORD point = ((DWORD)PLANE << 16) + c + i;
            if (BEFORE != 0) {
                s[n++] = (WCHAR)BEFORE;
            } else {
                s[n++] = '\n';
            }
            start[i] = n;
            if (point >= 0x10000) {
                s[n++] = (WCHAR)(0xd800 + ((point - 0x10000) >> 10));
                s[n++] = (WCHAR)(0xdc00 + (point & 0x3ff));
            } else {
                s[n++] = (WCHAR)point;
            }
            s[n++] = '\n';
        }
        analyze(s, n, 0, n);
        for (i = 0; i < 1024; i++) {
            kept[c + i] = script_of[start[i]];
            kept_shapes[c + i] = shape_of[start[i]];
        }
    }
}
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts(NAME);
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    sweep();
    ranges(BEFORE != 0 ? "after-a" : "alone");
    line("analyzer-release", release(analyzer));
    put(NAME ": done\r\n");
    ExitProcess(42);
}
