/*
 * 連なりの底の登録のハンドラを直に呼ぶ縦断シナリオ (guest/seh.h): 入口で FS:[0] が指す登録 (スレッドの
 * 始まりの __except) のハンドラに、巻き戻しの記録を渡して呼ぶ。答えを書く (呼べずに例外で終われば、
 * 終了コードがその番号)。
 */
#include "seh.h"

static Context context;

void entry(void) {
    Registration *bottom;
    ExceptionRecord record = {0xC0000027u, 2u, NULL, NULL, 0, {0}};
    void *written = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    bottom = head();
    line("before", 1);
    line("bottom.unwind", (DWORD)call_handler(bottom->handler, &record, bottom, &context, &written));
    ExitProcess(42);
}
