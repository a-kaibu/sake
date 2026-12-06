/*
 * 実行ファイルの資源を引く縦断シナリオ (kernel32 の FindResourceA・LoadResource・LockResource・SizeofResource・
 * FreeResource)。吉里吉里2 (VCL) は起動で RT_RCDATA の DVCLAL とフォームの資源を引いて読む。
 *
 * 資源は guest/findres.rc (名前 SAKEDATA と番号 7 の RT_RCDATA、文字列の種類 SAKETYPE の ITEM)。
 * - FindResourceA: 名前、小文字の名前、番号、"#10" の種類、"#7" の名前、文字列の種類、NULL のモジュール、無い名前、
 *   無い種類。答えはモジュールからの位置 (HRSRC はイメージの中の番地) と最後のエラー。
 * - LoadResource・LockResource・SizeofResource・FreeResource: 位置、大きさ、中身、答えと最後のエラー。NULL の HRSRC
 *   の LoadResource、NULL の LockResource。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);
IMPORT BOOL WINAPI FreeResource(HANDLE data);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u
#define ID(n) ((LPCSTR)(DWORD)(n))
#define RT_RCDATA ID(10)

static HANDLE module;

static DWORD offset(const void *at) {
    return at == NULL ? 0 : (DWORD)at - (DWORD)module;
}

static HANDLE find(const char *name, HANDLE in, LPCSTR id, LPCSTR type) {
    HANDLE found;
    SetLastError(MARK);
    found = FindResourceA(in, id, type);
    put(name);
    put("=");
    put_hex(offset(found));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return found;
}

static void use(const char *name, HANDLE found) {
    HANDLE loaded;
    const char *locked;
    DWORD size;
    DWORD i;
    SetLastError(MARK);
    loaded = LoadResource(module, found);
    put(name);
    put(".load=");
    put_hex(offset(loaded));
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    locked = LockResource(loaded);
    put(" lock_same=");
    put_hex(locked == (const char *)loaded);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    size = SizeofResource(module, found);
    put(" size=");
    put_hex(size);
    put(" error=");
    put_hex(GetLastError());
    put(" data=");
    for (i = 0; i < size && i < 12; i++) {
        char one[2];
        one[0] = locked[i] >= 0x20 && locked[i] < 0x7F ? locked[i] : '.';
        one[1] = 0;
        put(one);
    }
    SetLastError(MARK);
    put(" free=");
    put_hex((DWORD)FreeResource(loaded));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE named;
    HANDLE numbered;
    HANDLE typed;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("findres: start\r\n");
    module = GetModuleHandleA(NULL);
    named = find("find.name", module, "SAKEDATA", RT_RCDATA);
    find("find.lower", module, "sakedata", RT_RCDATA);
    numbered = find("find.id", module, ID(7), RT_RCDATA);
    find("find.hash_type", module, "SAKEDATA", "#10");
    find("find.hash_name", module, "#7", RT_RCDATA);
    typed = find("find.string_type", module, "ITEM", "SAKETYPE");
    find("find.string_type_lower", module, "item", "saketype");
    find("find.null_module", NULL, "SAKEDATA", RT_RCDATA);
    find("find.missing_name", module, "NODATA", RT_RCDATA);
    find("find.missing_id", module, ID(8), RT_RCDATA);
    find("find.missing_type", module, "SAKEDATA", ID(23));
    find("find.missing_string_type", module, "ITEM", "NOTYPE");
    use("named", named);
    use("numbered", numbered);
    use("typed", typed);
    SetLastError(MARK);
    line("load.null", offset(LoadResource(module, NULL)));
    line("load.null.error", GetLastError());
    SetLastError(MARK);
    line("lock.null", offset(LockResource(NULL)));
    line("lock.null.error", GetLastError());
    put("findres: exit\r\n");
    ExitProcess(42);
}
