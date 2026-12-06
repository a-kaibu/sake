/*
 * GetSystemMetrics の、プロセスで最初の一度だけ最後のエラーを 0 にする呼び出しの縦断シナリオ (user32):
 *
 * - 吉里吉里2 と同じく GetKeyboardType と LoadStringA (在る文字列、資源は guest/metricfirst.rc) を先に呼んでから、プロセスで最初の
 *   GetSystemMetrics (SM_MIDEASTENABLED 0x4A、`first.`)。
 * - SM_CXSIZE (0x1E) と SM_CXSMSIZE (0x34) の他の全ての番号を区切りごとに呼び (`segment.始め..終わり`、
 *   この順に一つずつ。実行ごとに値の変わる 0x5D は呼ばない。始めが終わりより大きければ下へ)、最後のエラーを 0 にした番号だけを書く (`zero.番号`)。
 *   吉里吉里2 の呼ぶ SM_DBCSENABLED (0x2A) を先に、SM_CXSIZE と SM_CXSMSIZE の間を次に置く (0 にした番号より後の
 *   番号は、同じ準備を共にしても 0 にしないので分からない)。
 * - 最後に SM_CXSIZE (`size.`): 0 にするなら、区切りのどの番号も SM_CXSIZE と同じ一度だけの準備をしない。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetKeyboardType(int which);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringA(HANDLE instance, DWORD id, char *buffer, int size);

#define MARK 1234u
#define SIZE 0x1E

static char buffer[0x400];

static void probe(int index) {
    if (index == SIZE || index == 0x34 || index == 0x5D) {
        return;
    }
    SetLastError(MARK);
    GetSystemMetrics(index);
    if (GetLastError() == 0) {
        put("zero.");
        put_hex((DWORD)index);
        put("\r\n");
    }
}

static void segment(int start, int end) {
    int index = start;
    int step = start <= end ? 1 : -1;
    put("segment.");
    put_hex((DWORD)start);
    put("..");
    put_hex((DWORD)end);
    put("\r\n");
    for (;;) {
        probe(index);
        if (index == end) {
            break;
        }
        index += step;
    }
}

void entry(void) {
    int value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("keyboard", (DWORD)GetKeyboardType(0));
    SetLastError(MARK);
    line("string", (DWORD)LoadStringA(GetModuleHandleA(NULL), 0xFF44, buffer, sizeof buffer));
    line("string.error", GetLastError());
    SetLastError(MARK);
    value = GetSystemMetrics(0x4A);
    line("first", (DWORD)value);
    line("first.error", GetLastError());
    segment(0x2A, 0x2A);
    segment(0x1F, 0x29);
    segment(0x2B, 0x33);
    segment(-1, -0x100);
    segment(0x2007, 0x2710);
    segment(0x35, 0x2006);
    segment(0, 0x1D);
    SetLastError(MARK);
    value = GetSystemMetrics(SIZE);
    line("size", (DWORD)value);
    line("size.error", GetLastError());
    put("metricfirst: exit\r\n");
    ExitProcess(42);
}
