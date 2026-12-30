/*
 * 写す先の無い BeginBufferedPaint と、DC の書き戻し先の無い BeginBufferedPaint が、後の BufferedPaintUnInit の最後のエラーの扱いを変えるかを、プロセスで初めての呼び出しから問う。
 */
#include "row.h"

typedef void *HANDLE_;
IMPORT HANDLE_ WINAPI BeginBufferedPaint(HANDLE_ target, const void *area, int format, const void *params, HANDLE_ *dc);
IMPORT long WINAPI BufferedPaintUnInit(void);

void entry(void) {
    HANDLE_ dc;
    DWORD value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    value = BeginBufferedPaint(0, 0, 0, 0, &dc) != 0;
    add_error(GetLastError());
    add_text("begin=");
    add_number(value);
    finish();
    SetLastError(MARK);
    value = (DWORD)BufferedPaintUnInit();
    add_error(GetLastError());
    add_text("uninit=");
    add_number(value);
    finish();
    ExitProcess(42);
}
