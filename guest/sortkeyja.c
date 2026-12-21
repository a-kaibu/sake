/*
 * 日本語の文字の並べ方の重みを問うゲスト (日本語版 Windows 実機、ANSI のコードページ 932)。体験版 206195984562 の WinRAR の
 * 自己解凍書庫は、注釈の行 "選択したフォルダに「いたずら体験版2」フォルダが作成され、その中に解凍されます" を lstrcmpiA で
 * 命令の名前 (Path・Silent・Title など 13 個) と比べる。その行の一つ一つの文字の LCMAP_SORTKEY のキー (大文字と小文字を区別する
 * ときとしないとき)、行の全体のキー、行と命令の名前の lstrcmpiA と CompareStringA (NORM_IGNORECASE) の答えを書く。
 * 書き方は guest/sortkey.c と同じ。
 */
#include "out.h"

IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR source, int source_length, char *target, int target_length);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int a_length, LPCSTR b, int b_length);
IMPORT int WINAPI lstrcmpiA(LPCSTR a, LPCSTR b);

#define LOCALE_USER_DEFAULT 0x0400u
#define LCMAP_SORTKEY 0x00000400u
#define NORM_IGNORECASE 0x00000001u

/* 体験版の注釈の行 (Shift_JIS 77 バイト)。 */
static const char sentence[] = "\x91\x49\x91\xf0\x82\xb5\x82\xbd\x83\x74\x83\x48\x83\x8b\x83\x5f\x82\xc9\x81\x75\x82\xa2\x82\xbd\x82\xb8\x82\xe7"
                           "\x91\xcc\x8c\xb1\x94\xc5\x32\x81\x76\x83\x74\x83\x48\x83\x8b\x83\x5f\x82\xaa\x8d\xec\x90\xac\x82\xb3\x82\xea\x81\x41"
                           "\x82\xbb\x82\xcc\x92\x86\x82\xc9\x89\xf0\x93\x80\x82\xb3\x82\xea\x82\xdc\x82\xb7";

/* 行の文字 (出てくる順、重なりなし)。 */
static const char *const chars[] = {
    "\x91\x49", "\x91\xf0", "\x82\xb5", "\x82\xbd", "\x83\x74", "\x83\x48", "\x83\x8b", "\x83\x5f", "\x82\xc9", "\x81\x75", "\x82\xa2",
    "\x82\xb8", "\x82\xe7", "\x91\xcc", "\x8c\xb1", "\x94\xc5", "\x32",     "\x81\x76", "\x82\xaa", "\x8d\xec", "\x90\xac", "\x82\xb3",
    "\x82\xea", "\x81\x41", "\x82\xbb", "\x82\xcc", "\x92\x86", "\x89\xf0", "\x93\x80", "\x82\xdc", "\x82\xb7",
};

/* 体験版が比べる命令の名前 (比べる順)。 */
static const char *const words[] = {
    "Path", "SavePath", "Silent", "Overwrite", "Title", "Text", "License", "Setup", "Presetup", "TempMode", "Shortcut", "Delete", "ExtSign",
};

static void key(const char *text, int count, DWORD flags) {
    unsigned char out_key[512];
    int i, n;
    n = LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY | flags, text, count, (char *)out_key, sizeof out_key);
    put_hex((DWORD)n);
    put(" [");
    for (i = 0; i < n; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[out_key[i] >> 4];
        pair[1] = digits[out_key[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("]");
}

static void hex_text(const char *text) {
    while (*text != 0) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[(unsigned char)*text >> 4];
        pair[1] = digits[(unsigned char)*text & 15];
        pair[2] = 0;
        put(pair);
        text++;
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sortkeyja: start\r\n");
    for (i = 0; i < sizeof chars / sizeof chars[0]; i++) {
        put("char.");
        hex_text(chars[i]);
        put(" case=");
        key(chars[i], -1, 0);
        put(" nocase=");
        key(chars[i], -1, NORM_IGNORECASE);
        put("\r\n");
    }
    put("line case=");
    key(sentence, -1, 0);
    put("\r\nline nocase=");
    key(sentence, -1, NORM_IGNORECASE);
    put("\r\n");
    for (i = 0; i < sizeof words / sizeof words[0]; i++) {
        put("cmp.");
        put(words[i]);
        put(" lstrcmpi=");
        put_hex((DWORD)lstrcmpiA(sentence, words[i]));
        put(" reverse=");
        put_hex((DWORD)lstrcmpiA(words[i], sentence));
        put(" compare=");
        put_hex((DWORD)CompareStringA(LOCALE_USER_DEFAULT, NORM_IGNORECASE, sentence, -1, words[i], -1));
        put("\r\n");
    }
    put("sortkeyja: end\r\n");
    ExitProcess(42);
}
