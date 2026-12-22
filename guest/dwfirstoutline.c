/*
 * DirectWrite の書体の方法が最後のエラーを 0 にする呼び出し: dwfirstface と同じ準備の後、輪郭・寸法・表・ファイルの順。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_first("dwfirstoutline");
    twice("outline", outline);
    twice("design", design);
    twice("table", table);
    twice("files", files);
    twice("loader", loaded);
    twice("analyze", analyzed);
    end_first("dwfirstoutline");
    ExitProcess(42);
}
