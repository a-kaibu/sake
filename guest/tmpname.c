/*
 * 一時ファイルの名前の縦断シナリオ (kernel32 の GetTempFileNameA)。古いゲームは Windows のディレクトリ (C:\Windows\) と
 * 空の接頭辞、番号 0 で一時ファイルを作る。
 *
 * - <名前>.ret: 返した番号 (番号を渡したとき) か、返した番号が時刻の下位 16 ビットの範囲か (番号 0 のとき)、最後のエラー。
 * - <名前>.name: 書いた名前の、ディレクトリの後の部分 (番号 0 のときは、返した番号の 16 進の大文字と .TMP の形か)。
 * - <名前>.file: ファイルができたか (GetFileAttributesA) と、消せたか。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT unsigned int WINAPI GetTempFileNameA(LPCSTR path, LPCSTR prefix, unsigned int unique, char *name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD millis);

#define MARK 1234u
#define DIR "sake_tmpname"
#define INVALID_ATTRIBUTES 0xFFFFFFFFu

static char name[300];

static const char *tail(const char *text) {
    const char *last = text;
    while (*text) {
        if (*text == '\\') {
            last = text + 1;
        }
        text++;
    }
    return last;
}

static int hex_name(const char *text, unsigned int number) {
    static const char digits[] = "0123456789ABCDEF";
    char expected[16];
    int at = 0;
    int shift;
    int started = 0;
    for (shift = 12; shift >= 0; shift -= 4) {
        unsigned digit = (number >> shift) & 0xFu;
        if (digit != 0 || started || shift == 0) {
            expected[at++] = digits[digit];
            started = 1;
        }
    }
    expected[at++] = '.';
    expected[at++] = 'T';
    expected[at++] = 'M';
    expected[at++] = 'P';
    expected[at] = 0;
    for (at = 0; expected[at] != 0; at++) {
        char got = text[at];
        if (got >= 'a' && got <= 'z') {
            got = (char)(got - 'a' + 'A');
        }
        if (got != expected[at]) {
            return 0;
        }
    }
    return text[at] == 0;
}

static void file_line(const char *label) {
    DWORD attributes = GetFileAttributesA(name);
    put(label);
    put(".file=");
    put_hex(attributes != INVALID_ATTRIBUTES);
    if (attributes != INVALID_ATTRIBUTES) {
        put(" delete=");
        put_hex(DeleteFileA(name));
    }
    put("\r\n");
}

static void given(const char *label, LPCSTR path, LPCSTR prefix, unsigned int unique) {
    unsigned int ret;
    name[0] = 'x';
    name[1] = 0;
    SetLastError(MARK);
    ret = GetTempFileNameA(path, prefix, unique, name);
    put(label);
    put(".ret=");
    put_hex(ret);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    put(label);
    put(".name=");
    put(ret != 0 ? tail(name) : name);
    put("\r\n");
    if (ret != 0) {
        file_line(label);
    }
}

/* 番号 0 の名前を続けて二つ作り、二つ目の番号が一つ目の次か。番号は GetTickCount から決まり、間に割り込みが入ると
 * 新しい時刻の番号になるので、二つとも同じ時刻のうちに作れた組で見る。 */
static int next_in_tick(void) {
    char other[300];
    int next = 0;
    int same = 0;
    int i;
    for (i = 0; i < 64 && !same; i++) {
        unsigned int first;
        unsigned int second;
        DWORD tick;
        Sleep(1);
        tick = GetTickCount();
        first = GetTempFileNameA(DIR, "", 0, other);
        second = GetTempFileNameA(DIR, "", 0, name);
        same = GetTickCount() == tick;
        next = first != 0 && second == ((first + 1u) & 0xFFFFu);
        DeleteFileA(other);
        DeleteFileA(name);
    }
    return same && next;
}

static unsigned int fresh(const char *label, LPCSTR path, LPCSTR prefix, int keep) {
    unsigned int ret;
    DWORD before;
    DWORD after;
    name[0] = 'x';
    name[1] = 0;
    before = GetTickCount() & 0xFFFFu;
    SetLastError(MARK);
    ret = GetTempFileNameA(path, prefix, 0, name);
    after = GetTickCount() & 0xFFFFu;
    put(label);
    put(".ret_in_ticks=");
    put_hex(ret != 0 && (before <= after ? ret >= before && ret <= after + 8 : ret >= before || ret <= after + 8));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    put(label);
    put(".name_hex=");
    put_hex(ret != 0 && hex_name(tail(name), ret));
    put("\r\n");
    if (ret != 0 && !keep) {
        file_line(label);
    }
    return ret;
}

void entry(void) {
    char kept[300];
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tmpname: start\r\n");
    CreateDirectoryA(DIR, NULL);
    given("unique", DIR, "", 0x1Au);
    given("prefix3", DIR "\\", "abcd", 0x12345u);
    given("prefix_upper", DIR, "Ab", 0xBEEFu);
    given("missing_dir", "sake_tmpname_missing", "", 7u);
    fresh("fresh", DIR, "", 1);
    for (i = 0; i < 300 && name[i] != 0; i++) {
        kept[i] = name[i];
    }
    kept[i] = 0;
    fresh("fresh2", DIR, "", 0);
    put("fresh2.next=");
    put_hex((DWORD)next_in_tick());
    put("\r\n");
    for (i = 0; i < 300 && kept[i] != 0; i++) {
        name[i] = kept[i];
    }
    name[i] = 0;
    file_line("fresh");
    fresh("fresh_missing", "sake_tmpname_missing", "", 0);
    fresh("windows", "C:\\Windows\\", "", 0);
    put("rmdir=");
    put_hex(RemoveDirectoryA(DIR));
    put("\r\n");
    put("tmpname: exit\r\n");
    ExitProcess(42);
}
