/*
 * 多バイトの文字の種類の縦断シナリオ (msvcrt.dll の _setmbcp・_getmbcp・_ismbblead):
 *
 * - 始まりの多バイトのコードページは 0 (GetACP と同じでない)。一バイトのコードページにすると _getmbcp は 0。
 * - 932・1252・0 (_MB_CP_SBCS)・_MB_CP_ANSI へ変え、_getmbcp と、0 から 255 の _ismbblead (0 でない
 *   バイトの範囲と、0x81 の値) と、上位のビットのある値を書く。無いコードページは -1 と errno。
 *
 * 各行の前に errno を 0 にし、関数の値と errno を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT DWORD WINAPI GetACP(void);

#define MB_CP_SBCS 0
#define MB_CP_ANSI (-3)

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" errno=");
    put_hex((DWORD)*_errno());
    put("\r\n");
}

/* _ismbblead が 0 でないバイトの範囲を「始まり-終わり」で書く。 */
static void leads(const char *name) {
    int b;
    int start = -1;
    put(name);
    put("=");
    for (b = 0; b <= 256; b++) {
        int lead = b < 256 && _ismbblead((unsigned int)b) != 0;
        if (lead && start < 0) {
            start = b;
        } else if (!lead && start >= 0) {
            put_hex((DWORD)start);
            put("-");
            put_hex((DWORD)(b - 1));
            put(" ");
            start = -1;
        }
    }
    put("\r\n");
}

static void page(const char *name, int code_page) {
    put("[");
    put(name);
    put("]\r\n");
    *_errno() = 0;
    result("set", (DWORD)_setmbcp(code_page));
    result("get", (DWORD)_getmbcp());
    leads("leads");
    result("lead.81", (DWORD)_ismbblead(0x81));
    result("lead.181", (DWORD)_ismbblead(0x181));
    result("lead.41", (DWORD)_ismbblead(0x41));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mbcs: start\r\n");
    line("start.same_as_acp", (DWORD)_getmbcp() == GetACP());
    line("start.lead.81", (DWORD)_ismbblead(0x81));
    page("932", 932);
    page("1252", 1252);
    page("sbcs", MB_CP_SBCS);
    page("missing", 12345);
    page("ansi", MB_CP_ANSI);
    line("ansi.same_as_acp", (DWORD)_getmbcp() == GetACP());
    put("mbcs: exit\r\n");
    ExitProcess(42);
}
