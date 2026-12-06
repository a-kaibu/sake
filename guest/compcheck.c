/*
 * WideCharToMultiByte(932) の WC_COMPOSITECHECK (0x200) と WC_COMPOSITECHECK|WC_SEPCHARS (0x220) の縦断シナリオ。
 * MSVC6 の C 実行時ライブラリの __crtLCMapStringA は、LCMapStringW の結果を WideCharToMultiByte(cp, 0x220) で
 * ANSI に戻す。WC_COMPOSITECHECK は基底の文字と非スペーシング文字の組を合成済みの文字にしてから変える。
 *
 * - diff.F.AAAA: 単位 AAAA..AAAA+FF から結合する記号 (GetStringTypeW の CT_CTYPE3 が C3_NONSPACING で C3_ALPHA でない単位。
 *   C3_NONSPACING と C3_ALPHA の両方を持つのは U+00E9 などの合成済みの文字) を除いた列を、
 *   フラグ F とフラグ無しで変えた結果が違う 256 単位 (違えば、違う一単位 single.F.UUUU も書く)。
 * - nonspacing.AAAA=N: その 256 単位の結合する記号の数 (0 でない所)。
 * - flags.F: 非スペーシング文字の無い列 "AbC" を各フラグで変えた値と最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned short WORD;

IMPORT BOOL WINAPI GetStringTypeW(DWORD type, const WCHAR *text, int len, WORD *types);
IMPORT int WINAPI WideCharToMultiByte(DWORD cp, DWORD flags, const WCHAR *wide, int wide_len, char *text, int len,
                                      const char *default_char, BOOL *used_default);

#define MARK 1234u
#define CHUNK 256u
#define C3_NONSPACING 0x1u
#define C3_ALPHA 0x8000u

static const char HEX[] = "0123456789abcdef";

static char row[256];
static DWORD at;

static void add(const char *text) {
    while (*text != 0 && at < sizeof(row) - 3) {
        row[at++] = *text++;
    }
}

static void add_hex(DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0 && at < sizeof(row) - 3; i--) {
        row[at++] = HEX[(value >> (4 * i)) & 0xFu];
    }
}

static void flush(void) {
    row[at++] = '\r';
    row[at++] = '\n';
    row[at] = 0;
    put(row);
    at = 0;
}

static WCHAR text[CHUNK];
static WORD types[CHUNK];
static char plain[CHUNK * 2 + 8];
static char checked[CHUNK * 2 + 8];

static int same(const char *a, int na, const char *b, int nb) {
    int i;
    if (na != nb) {
        return 0;
    }
    for (i = 0; i < na; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static void add_bytes(const char *p, int n) {
    int i;
    for (i = 0; i < n; i++) {
        add_hex((unsigned char)p[i], 2);
    }
}

static void scan(DWORD flags) {
    DWORD first;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        DWORD n = 0;
        DWORD skipped = 0;
        int np;
        int nc;
        WCHAR all[CHUNK];
        for (i = 0; i < CHUNK; i++) {
            all[i] = (WCHAR)(first + i);
        }
        GetStringTypeW(4, all, (int)CHUNK, types);
        for (i = 0; i < CHUNK; i++) {
            if ((types[i] & C3_NONSPACING) != 0 && (types[i] & C3_ALPHA) == 0) {
                skipped++;
            } else {
                text[n++] = all[i];
            }
        }
        if (flags == 0x200u && skipped != 0) {
            add("nonspacing.");
            add_hex(first, 4);
            add("=");
            add_hex(skipped, 4);
            flush();
        }
        if (n == 0) {
            continue;
        }
        np = WideCharToMultiByte(932, 0, text, (int)n, plain, (int)sizeof(plain), NULL, NULL);
        nc = WideCharToMultiByte(932, flags, text, (int)n, checked, (int)sizeof(checked), NULL, NULL);
        if (!same(plain, np, checked, nc)) {
            add("diff.");
            add_hex(flags, 3);
            add(".");
            add_hex(first, 4);
            flush();
            for (i = 0; i < n; i++) {
                np = WideCharToMultiByte(932, 0, &text[i], 1, plain, 8, NULL, NULL);
                nc = WideCharToMultiByte(932, flags, &text[i], 1, checked, 8, NULL, NULL);
                if (!same(plain, np, checked, nc)) {
                    add("single.");
                    add_hex(flags, 3);
                    add(".");
                    add_hex(text[i], 4);
                    add("=");
                    add_bytes(checked, nc);
                    add(" plain=");
                    add_bytes(plain, np);
                    flush();
                }
            }
        }
    }
}

void entry(void) {
    static const DWORD FLAGS[3] = {0x200, 0x220, 0x2a0};
    static const WCHAR ABC[3] = {'A', 'b', 'C'};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("compcheck: start\r\n");
    for (i = 0; i < 3; i++) {
        char bytes[8];
        int n;
        DWORD error;
        bytes[0] = 0;
        SetLastError(MARK);
        n = WideCharToMultiByte(932, FLAGS[i], ABC, 3, bytes, 8, NULL, NULL);
        error = GetLastError();
        add("flags.");
        add_hex(FLAGS[i], 3);
        add("=");
        add_hex((DWORD)n, 8);
        add(" error=");
        add_hex(error, 8);
        if (n > 0) {
            add(" bytes=");
            add_bytes(bytes, n);
        }
        flush();
    }
    scan(0x200);
    scan(0x220);
    put("compcheck: exit\r\n");
    ExitProcess(42);
}
