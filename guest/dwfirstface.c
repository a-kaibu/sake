/*
 * DirectWrite の書体の方法が、最後のエラーを 0 にするのはどの呼び出しか。同じ呼び出しを二度ずつ行い、最後のエラーを書く。
 * 初めの寸法・表・輪郭・ファイルの順は、名前の終わりが違うゲスト (dwfirsttable・dwfirstoutline・dwfirstfile) で入れ替える。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfirstface.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_first("dwfirstface");
    twice("design", design);
    twice("table", table);
    twice("outline", outline);
    twice("files", files);
    twice("loader", loaded);
    twice("analyze", analyzed);
    end_first("dwfirstface");
    ExitProcess(42);
}
