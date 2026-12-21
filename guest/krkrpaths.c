/*
 * 吉里吉里2 の起動が呼ぶ道筋と版の関数の縦断シナリオ (version の GetFileVersionInfoSizeA・GetFileVersionInfoA・
 * VerQueryValueA、shell32 の SHGetSpecialFolderPathA、mpr の WNetGetUniversalNameA)。
 *
 * - 版の情報: 自分の実行ファイル (guest/krkrpaths.rc の VERSIONINFO) の大きさ・ハンドルの出力・最後のエラー、
 *   GetFileVersionInfoA の入れ物の全てのバイト (16 バイトずつ)、小さい入れ物、無いファイル、
 *   VerQueryValueA の "\"・Translation・FileVersion の位置と長さと中身、無い名前。
 * - SHGetSpecialFolderPathA: CSIDL_PERSONAL・CSIDL_APPDATA の答え・最後のエラーと、道筋の形 (C:\Users\ で始まり
 *   \Documents・\AppData\Roaming で終わる。利用者の名前は機械ごとなので出さない)。
 * - WNetGetUniversalNameA: 手元の道筋 (在る・無い) の答えと最後のエラーと大きさの出力。
 * - GetFileVersionInfoSizeA のハンドルの出力が NULL のとき (自分の実行ファイル・無いファイル) の大きさと最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(LPCSTR name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI VerQueryValueA(const void *block, LPCSTR sub, void **value, DWORD *len);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT DWORD WINAPI WNetGetUniversalNameA(LPCSTR path, DWORD level, void *buffer, DWORD *size);

#define MARK 1234u
#define CSIDL_PERSONAL 5
#define CSIDL_APPDATA 0x1A
#define UNIVERSAL_NAME_INFO_LEVEL 1u

static unsigned char data[4096];
static char path[300];

static int starts(const char *text, const char *prefix) {
    DWORD i;
    for (i = 0; prefix[i] != 0; i++) {
        if (text[i] != prefix[i]) {
            return 0;
        }
    }
    return 1;
}

static int ends(const char *text, const char *suffix) {
    DWORD a = length(text);
    DWORD b = length(suffix);
    return a >= b && starts(text + a - b, suffix);
}

static void dump(const char *name, DWORD size) {
    DWORD at;
    for (at = 0; at < size; at += 16) {
        DWORD i;
        put(name);
        put(".");
        put_hex(at);
        put(" ");
        for (i = 0; i < 16 && at + i < size; i++) {
            static const char digits[] = "0123456789abcdef";
            char pair[3];
            pair[0] = digits[data[at + i] >> 4];
            pair[1] = digits[data[at + i] & 0xF];
            pair[2] = 0;
            put(pair);
        }
        put("\r\n");
    }
}

static void query(const char *name, const char *sub) {
    void *value = (void *)0x12345678;
    DWORD len = 0xEEEEEEEEu;
    BOOL ok;
    SetLastError(MARK);
    ok = VerQueryValueA(data, sub, &value, &len);
    put(name);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(GetLastError());
    put(" len=");
    put_hex(len);
    put(" offset=");
    put_hex(value == (void *)0x12345678 ? 0xFFFFFFFFu : (DWORD)((unsigned char *)value - data));
    put("\r\n");
}

static void special(const char *name, int folder, const char *suffix) {
    char buffer[300];
    BOOL ok;
    buffer[0] = 0;
    SetLastError(MARK);
    ok = SHGetSpecialFolderPathA(NULL, buffer, folder, FALSE);
    put(name);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(GetLastError());
    put(" users=");
    put_hex(starts(buffer, "C:\\Users\\"));
    put(" suffix=");
    put_hex(ends(buffer, suffix));
    put("\r\n");
}

static void universal(const char *name, const char *local) {
    DWORD size = 256;
    DWORD answer;
    SetLastError(MARK);
    answer = WNetGetUniversalNameA(local, UNIVERSAL_NAME_INFO_LEVEL, data, &size);
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put(" size=");
    put_hex(size);
    put("\r\n");
}

void entry(void) {
    DWORD handle = 0xEEEEEEEEu;
    DWORD size;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("krkrpaths: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);

    SetLastError(MARK);
    size = GetFileVersionInfoSizeA(path, &handle);
    put("size=");
    put_hex(size);
    put(" handle=");
    put_hex(handle);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    line("info", GetFileVersionInfoA(path, 0, size, data));
    line("info.error", GetLastError());
    dump("bytes", size + 16);
    query("query.root", "\\");
    query("query.translation", "\\VarFileInfo\\Translation");
    query("query.version", "\\StringFileInfo\\041104b0\\FileVersion");
    query("query.missing", "\\StringFileInfo\\041104b0\\Missing");
    dump("after", size + 16);

    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    line("small", GetFileVersionInfoA(path, 0, 64, data));
    line("small.error", GetLastError());
    dump("small", 80);

    handle = 0xEEEEEEEEu;
    SetLastError(MARK);
    size = GetFileVersionInfoSizeA("sake-missing.exe", &handle);
    put("missing.size=");
    put_hex(size);
    put(" handle=");
    put_hex(handle);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");

    special("personal", CSIDL_PERSONAL, "\\Documents");
    special("appdata", CSIDL_APPDATA, "\\AppData\\Roaming");

    universal("unc.windows", "C:\\Windows");
    universal("unc.missing", "C:\\sake-missing-folder");

    SetLastError(MARK);
    size = GetFileVersionInfoSizeA(path, NULL);
    put("null_handle.size=");
    put_hex(size);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
    size = GetFileVersionInfoSizeA("sake-missing.exe", NULL);
    put("null_handle.missing=");
    put_hex(size);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    put("krkrpaths: exit\r\n");
    ExitProcess(42);
}
