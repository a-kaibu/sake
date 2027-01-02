/*
 * どの地域の並べ方が不変の地域と同じかを、LCMapStringW(LCMAP_SORTKEY) のキーの要約で問うゲスト。地域ごとに、
 * ASCII の一文字と英字の二文字・三文字の組、BMP の一文字ずつ (0x1000 ごと) のキーの FNV-1a を書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *from, int count, WCHAR *to, int size);

#define LCMAP_SORTKEY 0x00000400u

static const DWORD locales[] = {
    0x007F, 0x0400, 0x0409, 0x0809, 0x0411, 0x0407, 0x10407, 0x040C, 0x0410, 0x0C0A, 0x0413, 0x0416, 0x0816,
    0x0419, 0x0412, 0x0804, 0x0404, 0x0C04, 0x041E, 0x0401, 0x040D, 0x0408, 0x041D, 0x040B, 0x0415, 0x041F,
    0x041A, 0x0424, 0x0418, 0x0422, 0x0421, 0x040F, 0x0436, 0x0009, 0x0011, 0x0012, 0x0004, 0x0007, 0x000A,
    0x000C, 0x0019, 0x1007F, 0x30404, 0x20804, 0x0439, 0x0429, 0x0420, 0x0402, 0x042F, 0x043E,
};

static DWORD fold(DWORD hash, DWORD locale, DWORD flags, const WCHAR *text, int count) {
    unsigned char bytes[64];
    int i, n;
    n = LCMapStringW(locale, LCMAP_SORTKEY | flags, text, count, (WCHAR *)bytes, sizeof bytes);
    hash = (hash ^ (DWORD)n) * 16777619u;
    for (i = 0; i < n; i++) {
        hash = (hash ^ bytes[i]) * 16777619u;
    }
    return hash;
}

static DWORD letters(DWORD locale, DWORD flags) {
    static const char *const longer[] = {"dzs", "ccs", "ddz", "ddzs", "ssz", "ngh", "tty", "nny", "lly", "DZs", "Dzs"};
    DWORD hash = 2166136261u, k;
    WCHAR text[8];
    int a, b, i, caps;
    for (a = 0x20; a < 0x7F; a++) {
        text[0] = (WCHAR)a;
        hash = fold(hash, locale, flags, text, 1);
    }
    for (caps = 0; caps < 3; caps++) {
        for (a = 0; a < 26; a++) {
            for (b = 0; b < 26; b++) {
                text[0] = (WCHAR)((caps > 0 ? 'A' : 'a') + a);
                text[1] = (WCHAR)((caps > 1 ? 'A' : 'a') + b);
                hash = fold(hash, locale, flags, text, 2);
            }
        }
    }
    for (k = 0; k < sizeof longer / sizeof longer[0]; k++) {
        for (i = 0; longer[k][i] != 0; i++) {
            text[i] = (WCHAR)longer[k][i];
        }
        hash = fold(hash, locale, flags, text, i);
    }
    return hash;
}

void entry(void) {
    DWORD i, block, c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcsurvey: start\r\n");
    for (i = 0; i < sizeof locales / sizeof locales[0]; i++) {
        put_hex(locales[i]);
        put(" ");
        put_hex(letters(locales[i], 0));
        put(" ");
        put_hex(letters(locales[i], 1));
        for (block = 0; block < 16; block++) {
            DWORD hash = 2166136261u;
            for (c = 0; c < 0x1000; c++) {
                WCHAR one = (WCHAR)(block * 0x1000 + c);
                hash = fold(hash, locales[i], 0, &one, 1);
            }
            put(" ");
            put_hex(hash);
        }
        put("\r\n");
    }
    put("lcsurvey: end\r\n");
    ExitProcess(42);
}
