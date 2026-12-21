/*
 * 地域の名前で問う大文字・小文字の写し (kernel32 の LCMapStringEx)。Visual C++ 2015 以後の C 実行時ライブラリは
 * 起動 (setSBUpLow) で、GetUserDefaultLocaleName の名前と LCMAP_LOWERCASE・LCMAP_UPPERCASE で 256 単位を引く
 * (先の大きさ 0 で数を問うてから写す)。
 *
 * - ex.N.lower・ex.N.upper: 名前 N の写しで、LCMapStringW(0x411) と違う単位の数 (全ての単位を 256 単位ずつ問う)。
 *   問いが 256 を返さない所は ex.N.len.AAAA=答え error=最後のエラー。
 * - call.*: 関数の約束 (NULL の名前、長さ -1、足りない入れ物、0 のフラグ、版の情報・予約・並べ方のハンドル)。
 *   各行の前に最後のエラーを 1234 にする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len);
IMPORT int WINAPI LCMapStringEx(const WCHAR *name, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len,
                                void *version, void *reserved, DWORD sort);

#define MARK 1234u
#define FILLER 0xEEEEu
#define LCMAP_LOWERCASE 0x100u
#define LCMAP_UPPERCASE 0x200u
#define CHUNK 256u

static WCHAR text[CHUNK];
static WCHAR base[CHUNK];
static WCHAR mapped[CHUNK];

static const WCHAR EN_US[] = {'e', 'n', '-', 'U', 'S', 0};
static const WCHAR JA_JP[] = {'j', 'a', '-', 'J', 'P', 0};
static const WCHAR SYSTEM[] = {'!', 'x', '-', 's', 'y', 's', '-', 'd', 'e', 'f', 'a', 'u', 'l', 't', '-',
                               'l', 'o', 'c', 'a', 'l', 'e', 0};
static const WCHAR INVARIANT[] = {0};
static const WCHAR BAD[] = {'x', 'x', '-', 'Z', 'Z', 0};
static const WCHAR UPPER_EN[] = {'E', 'N', '-', 'u', 's', 0};

static const WCHAR JA[] = {'j', 'a', 0};
static const WCHAR EN[] = {'e', 'n', 0};

static const WCHAR *const NAMES[8] = {EN_US, JA_JP, SYSTEM, INVARIANT, UPPER_EN, NULL, JA, EN};
static const char *const LABELS[8] = {"en-US", "ja-JP", "system", "invariant", "EN-us", "null", "ja", "en"};

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void clear(WCHAR *p, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        p[i] = (WCHAR)FILLER;
    }
}

static void show(const char *name, const WCHAR *p, DWORD n) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < n; i++) {
        put(i == 0 ? "" : " ");
        put_hex(p[i]);
    }
    put("\r\n");
}

/* 名前 NAMES[k] の写し flags を全ての単位で LCMapStringW(0x411) と比べる。 */
static void scan(DWORD k, DWORD flags, const char *kind) {
    DWORD first;
    DWORD differ = 0;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        int n;
        for (i = 0; i < CHUNK; i++) {
            text[i] = (WCHAR)(first + i);
        }
        clear(base, CHUNK);
        clear(mapped, CHUNK);
        LCMapStringW(0x411u, flags, text, (int)CHUNK, base, (int)CHUNK);
        SetLastError(MARK);
        n = LCMapStringEx(NAMES[k], flags, text, (int)CHUNK, mapped, (int)CHUNK, NULL, NULL, 0);
        if (n != (int)CHUNK) {
            put("ex.");
            put(LABELS[k]);
            put(".");
            put(kind);
            put(".len.");
            put_hex(first);
            result("", (DWORD)n);
            return;
        }
        for (i = 0; i < CHUNK; i++) {
            if (mapped[i] != base[i]) {
                differ++;
            }
        }
    }
    put("ex.");
    put(LABELS[k]);
    put(".");
    put(kind);
    line("", differ);
}

void entry(void) {
    WCHAR abc[4];
    WCHAR dest[8];
    DWORD k;
    DWORD version[5];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmapex: start\r\n");
    abc[0] = 'A';
    abc[1] = 'b';
    abc[2] = 0;
    abc[3] = 'C';

    for (k = 0; k < 8; k++) {
        scan(k, LCMAP_LOWERCASE, "lower");
        scan(k, LCMAP_UPPERCASE, "upper");
    }

    SetLastError(MARK);
    result("call.size", (DWORD)LCMapStringEx(JA_JP, LCMAP_LOWERCASE, abc, 2, NULL, 0, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.size_minus1", (DWORD)LCMapStringEx(JA_JP, LCMAP_LOWERCASE, abc, -1, NULL, 0, NULL, NULL, 0));
    clear(dest, 8);
    SetLastError(MARK);
    result("call.minus1", (DWORD)LCMapStringEx(EN_US, LCMAP_UPPERCASE, abc, -1, dest, 8, NULL, NULL, 0));
    show("call.minus1.dest", dest, 4);
    clear(dest, 8);
    SetLastError(MARK);
    result("call.short", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 2, dest, 1, NULL, NULL, 0));
    show("call.short.dest", dest, 2);
    SetLastError(MARK);
    result("call.zero_len", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 0, dest, 8, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.null_text", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, NULL, 2, dest, 8, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.null_dest", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 2, NULL, 8, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.flags0", (DWORD)LCMapStringEx(JA_JP, 0, abc, 2, dest, 8, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.bad_name", (DWORD)LCMapStringEx(BAD, LCMAP_UPPERCASE, abc, 2, dest, 8, NULL, NULL, 0));
    SetLastError(MARK);
    result("call.bad_name_size", (DWORD)LCMapStringEx(BAD, LCMAP_UPPERCASE, abc, 2, NULL, 0, NULL, NULL, 0));
    for (k = 0; k < 5; k++) {
        version[k] = 0;
    }
    clear(dest, 8);
    SetLastError(MARK);
    result("call.version", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 2, dest, 8, version, NULL, 0));
    show("call.version.dest", dest, 2);
    clear(dest, 8);
    SetLastError(MARK);
    result("call.reserved", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 2, dest, 8, NULL, version, 0));
    show("call.reserved.dest", dest, 2);
    clear(dest, 8);
    SetLastError(MARK);
    result("call.sort", (DWORD)LCMapStringEx(JA_JP, LCMAP_UPPERCASE, abc, 2, dest, 8, NULL, NULL, 1));
    show("call.sort.dest", dest, 2);
    put("lcmapex: exit\r\n");
    ExitProcess(42);
}
