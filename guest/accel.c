/*
 * 実行ファイルの資源のアクセラレータの表の縦断シナリオ (user32 の LoadAcceleratorsA・CopyAcceleratorTableA・
 * DestroyAcceleratorTable)。NScripter は起動で LoadAcceleratorsA(実行ファイル, "IDA_ACE") を呼ぶ。
 *
 * 資源は guest/accel.rc (名前 SAKEACC の 6 行の表と、番号 5 の 1 行の表)。
 * - 名前 (大文字と小文字を変えて)・番号・無い名前・無い番号で読む。同じ表を二度読むと同じハンドルか。
 * - CopyAcceleratorTableA で行の数と各行 (fVirt・key・cmd。終わりの印 0x80 が残るか) を読む。小さい入れ物。
 * - DestroyAcceleratorTable の後で、同じハンドルで写せるか、読み直すと同じハンドルか。
 * ハンドルの数値は書かず、NULL か、どれと同じかだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    unsigned char fVirt;
    unsigned short key;
    unsigned short cmd;
} ACCEL;

IMPORT HANDLE WINAPI LoadAcceleratorsA(HANDLE instance, LPCSTR name);
IMPORT int WINAPI CopyAcceleratorTableA(HANDLE table, ACCEL *entries, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);

#define MARK 1234u
#define ID(n) ((LPCSTR)(DWORD)(n))

static HANDLE named;

static HANDLE loaded(const char *name, HANDLE instance, LPCSTR id) {
    HANDLE table;
    SetLastError(MARK);
    table = LoadAcceleratorsA(instance, id);
    put(name);
    put("=");
    put_hex(table != NULL);
    put(" same=");
    put_hex(named != NULL && table == named);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return table;
}

static void copy(const char *name, HANDLE table, int room) {
    ACCEL entries[8];
    int i;
    int n;
    for (i = 0; i < 8; i++) {
        entries[i].fVirt = 0xEE;
        entries[i].key = 0xEEEE;
        entries[i].cmd = 0xEEEE;
    }
    SetLastError(MARK);
    n = CopyAcceleratorTableA(table, room < 0 ? NULL : entries, room < 0 ? 0 : room);
    put(name);
    put(".count=");
    put_hex((DWORD)n);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    for (i = 0; i < 8 && room > 0; i++) {
        put(name);
        put(".row=");
        put_hex(entries[i].fVirt);
        put(" ");
        put_hex(entries[i].key);
        put(" ");
        put_hex(entries[i].cmd);
        put("\r\n");
    }
}

void entry(void) {
    HANDLE module;
    HANDLE numbered;
    HANDLE again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("accel: start\r\n");
    module = GetModuleHandleA(NULL);

    named = NULL;
    named = loaded("load.named", module, "SAKEACC");
    loaded("load.named.again", module, "SAKEACC");
    loaded("load.lower", module, "sakeacc");
    loaded("load.null_module", NULL, "SAKEACC");
    numbered = loaded("load.id", module, ID(5));
    loaded("load.missing", module, "NOSUCH");
    loaded("load.missing_id", module, ID(77));

    copy("named.query", named, -1);
    copy("named.all", named, 8);
    copy("named.two", named, 2);
    copy("id.all", numbered, 8);

    SetLastError(MARK);
    put("destroy=");
    put_hex((DWORD)DestroyAcceleratorTable(named));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    copy("destroyed", named, -1);
    again = loaded("load.after_destroy", module, "SAKEACC");
    SetLastError(MARK);
    put("destroy.id=");
    put_hex((DWORD)DestroyAcceleratorTable(numbered));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    (void)again;
    put("accel: exit\r\n");
    ExitProcess(42);
}
