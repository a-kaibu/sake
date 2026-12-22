/*
 * DirectWrite の書体の方法が最後のエラーを 0 にする呼び出し: dwfirstface と同じ準備の後、表・寸法・輪郭・ファイルの順。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_first("dwfirsttable");
    twice("table", table);
    twice("design", design);
    twice("outline", outline);
    twice("files", files);
    twice("analyze", analyzed);
    twice("loader", loaded);
    end_first("dwfirsttable");
    ExitProcess(42);
}
