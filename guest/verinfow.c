/*
 * 版の情報の UTF-16 版の縦断シナリオ (version の GetFileVersionInfoW・VerQueryValueW)。Unicode の体験版は起動で自分の
 * 実行ファイルの版の情報を GetFileVersionInfoW で読み、VerQueryValueW で "\VarFileInfo\Translation" と
 * "\StringFileInfo\041104b0\FileVersion" を引く。資源は guest/verinfow.rc (guest/krkrpaths.rc と同じ)。
 *
 * - size: GetFileVersionInfoSizeW の大きさ。info: 大きさの入れ物 (0xCC で埋める) への GetFileVersionInfoW の答えと最後の
 *   エラー (前に 1234 にする)、資源の長さ len (先頭の語)、len の位置の 4 バイト、GetFileVersionInfoA の入れ物と全て同じか。
 * - small: len - 1 の入れ物の答えと最後のエラー、入れ物の先頭の 4 バイト (触ったか)。
 * - 引く道筋ごと: 答え、最後のエラー、値の位置 (入れ物の先頭から)、長さ、値の先頭の 4 バイト。文字の値は UTF-16 の
 *   文字を ASCII にして書く。無い道筋は長さの出力 (前に 0x5A5A5A5A)。
 * - after_query: 引いた後の入れ物が GetFileVersionInfoA の入れ物と同じか (VerQueryValueW が写しを書くか)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT DWORD WINAPI GetFileVersionInfoSizeW(const WCHAR *name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoW(const WCHAR *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI GetFileVersionInfoA(const char *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI VerQueryValueW(const void *block, const WCHAR *sub, void **value, UINT *len);

#define MARK 1234u
#define SIZE 4096

static unsigned char wide_block[SIZE];
static unsigned char ansi_block[SIZE];
static unsigned char small_block[SIZE];

static const WCHAR ROOT[] = {'\\',0};
static const WCHAR TRANSLATION[] = {'\\','V','a','r','F','i','l','e','I','n','f','o','\\','T','r','a','n','s','l','a','t','i','o','n',0};
static const WCHAR FILE_VERSION[] = {'\\','S','t','r','i','n','g','F','i','l','e','I','n','f','o','\\','0','4','1','1','0','4','b','0','\\','F','i','l','e','V','e','r','s','i','o','n',0};
static const WCHAR PRODUCT_LOWER[] = {'\\','s','t','r','i','n','g','f','i','l','e','i','n','f','o','\\','0','4','1','1','0','4','B','0','\\','p','r','o','d','u','c','t','n','a','m','e',0};
static const WCHAR MISSING[] = {'\\','S','t','r','i','n','g','F','i','l','e','I','n','f','o','\\','0','4','1','1','0','4','b','0','\\','N','o','p','e',0};

static DWORD word_at(const unsigned char *p) {
    return (DWORD)p[0] | (DWORD)p[1] << 8 | (DWORD)p[2] << 16 | (DWORD)p[3] << 24;
}

static DWORD same(const unsigned char *a, const unsigned char *b, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static void query(const char *name, const WCHAR *sub, int text) {
    void *value = (void *)0x5A5A5A5Au;
    UINT len = 0x5A5A5A5Au;
    BOOL ok;
    DWORD error;
    SetLastError(MARK);
    ok = VerQueryValueW(wide_block, sub, &value, &len);
    error = GetLastError();
    put(name);
    put(".ok=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put(" len=");
    put_hex(len);
    if (ok) {
        put(" at=");
        put_hex((DWORD)((unsigned char *)value - wide_block));
        put(" head=");
        put_hex(word_at((const unsigned char *)value));
        if (text) {
            const WCHAR *chars = (const WCHAR *)value;
            UINT i;
            char one[2];
            put(" text=");
            one[1] = 0;
            for (i = 0; i < 32 && chars[i] != 0; i++) {
                one[0] = chars[i] < 0x80 ? (char)chars[i] : '?';
                put(one);
            }
        }
    }
    put("\r\n");
}

void entry(void) {
    char path[260];
    WCHAR wide[260];
    DWORD i, size, len, handle;
    BOOL ok;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verinfow: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    for (i = 0; i < 259 && path[i] != 0; i++) {
        wide[i] = (unsigned char)path[i];
    }
    wide[i] = 0;
    size = GetFileVersionInfoSizeW(wide, &handle);
    put("size=");
    put_hex(size);
    put("\r\n");
    for (i = 0; i < SIZE; i++) {
        wide_block[i] = 0xCC;
        ansi_block[i] = 0xCC;
        small_block[i] = 0xCC;
    }
    GetFileVersionInfoA(path, 0, size, ansi_block);
    SetLastError(MARK);
    ok = GetFileVersionInfoW(wide, 0, size, wide_block);
    len = (DWORD)wide_block[0] | (DWORD)wide_block[1] << 8;
    put("info.ok=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put(" len=");
    put_hex(len);
    put(" tail=");
    put_hex(word_at(wide_block + len));
    put(" same_as_a=");
    put_hex(same(wide_block, ansi_block, SIZE));
    put("\r\n");
    SetLastError(MARK);
    ok = GetFileVersionInfoW(wide, 0, len - 1, small_block);
    put("small.ok=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put(" head=");
    put_hex(word_at(small_block));
    put("\r\n");
    query("root", ROOT, 0);
    query("translation", TRANSLATION, 0);
    query("file_version", FILE_VERSION, 1);
    query("product_lower", PRODUCT_LOWER, 1);
    query("missing", MISSING, 0);
    put("after_query.same_as_a=");
    put_hex(same(wide_block, ansi_block, SIZE));
    put("\r\n");
    put("verinfow: exit\r\n");
    ExitProcess(42);
}
