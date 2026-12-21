/*
 * 実行ファイルの資源を UTF-16 の名前で引く縦断シナリオ (kernel32 の FindResourceW)。体験版 47d8 は
 * FindResourceW(NULL, MAKEINTRESOURCE(0x83), L"TEXT") で文字列の種類の番号の資源を引く。
 *
 * 資源は guest/findresw.rc (名前 SAKEDATA と番号 7 の RT_RCDATA、文字列の種類 SAKETYPE の ITEM と番号 9)。
 * 名前、小文字の名前、番号、"#10" の種類、"#7" の名前、文字列の種類 (名前と番号)、小文字の種類、NULL のモジュール、
 * 無い名前・番号・種類を引き、答えのモジュールからの位置と最後のエラー (前に 1234 にする)、FindResourceA と同じ答えかを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI FindResourceW(HANDLE module, const unsigned short *name, const unsigned short *type);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u
#define IDA(n) ((LPCSTR)(DWORD)(n))
#define IDW(n) ((const unsigned short *)(DWORD)(n))

static HANDLE module;

static DWORD offset(const void *at) {
    return at == NULL ? 0 : (DWORD)at - (DWORD)module;
}

static void find(const char *name, HANDLE in, const unsigned short *id, const unsigned short *type, LPCSTR id_a, LPCSTR type_a) {
    HANDLE found;
    DWORD error;
    SetLastError(MARK);
    found = FindResourceW(in, id, type);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(offset(found));
    put(" error=");
    put_hex(error);
    put(" same_as_a=");
    put_hex(FindResourceA(in, id_a, type_a) == found);
    put("\r\n");
}

void entry(void) {
    static const unsigned short sakedata[] = {'S', 'A', 'K', 'E', 'D', 'A', 'T', 'A', 0};
    static const unsigned short lower[] = {'s', 'a', 'k', 'e', 'd', 'a', 't', 'a', 0};
    static const unsigned short hash_type[] = {'#', '1', '0', 0};
    static const unsigned short hash_name[] = {'#', '7', 0};
    static const unsigned short item[] = {'I', 'T', 'E', 'M', 0};
    static const unsigned short saketype[] = {'S', 'A', 'K', 'E', 'T', 'Y', 'P', 'E', 0};
    static const unsigned short saketype_lower[] = {'s', 'a', 'k', 'e', 't', 'y', 'p', 'e', 0};
    static const unsigned short nodata[] = {'N', 'O', 'D', 'A', 'T', 'A', 0};
    static const unsigned short notype[] = {'N', 'O', 'T', 'Y', 'P', 'E', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("findresw: start\r\n");
    module = GetModuleHandleA(NULL);
    find("find.name", module, sakedata, IDW(10), "SAKEDATA", IDA(10));
    find("find.lower", module, lower, IDW(10), "sakedata", IDA(10));
    find("find.id", module, IDW(7), IDW(10), IDA(7), IDA(10));
    find("find.hash_type", module, sakedata, hash_type, "SAKEDATA", "#10");
    find("find.hash_name", module, hash_name, IDW(10), "#7", IDA(10));
    find("find.string_type", module, item, saketype, "ITEM", "SAKETYPE");
    find("find.id_string_type", module, IDW(9), saketype, IDA(9), "SAKETYPE");
    find("find.id_string_type_lower", module, IDW(9), saketype_lower, IDA(9), "saketype");
    find("find.null_module", NULL, IDW(9), saketype, IDA(9), "SAKETYPE");
    find("find.missing_name", module, nodata, IDW(10), "NODATA", IDA(10));
    find("find.missing_id", module, IDW(8), saketype, IDA(8), "SAKETYPE");
    find("find.missing_type", module, sakedata, IDW(23), "SAKEDATA", IDA(23));
    find("find.missing_string_type", module, IDW(9), notype, IDA(9), "NOTYPE");
    put("findresw: exit\r\n");
    ExitProcess(42);
}
