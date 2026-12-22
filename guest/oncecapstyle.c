/* システムメニューの無い題名の欄のポップアップで、プロセスで最初に枠に触るのが SetWindowLongA(GWL_EXSTYLE) のときの最後のエラーとメッセージ
 * (guest/oncecap.h)。 */
#include "oncecap.h"

static DWORD touch(HWND hwnd) {
    return (DWORD)SetWindowLongA(hwnd, GWL_EXSTYLE, 0x10);
}
