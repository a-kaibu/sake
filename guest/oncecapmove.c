/* システムメニューの無い題名の欄のポップアップで、プロセスで最初に枠に触るのが MoveWindow のときの最後のエラーとメッセージ
 * (guest/oncecap.h)。 */
#include "oncecap.h"

static DWORD touch(HWND hwnd) {
    return (DWORD)MoveWindow(hwnd, 120, 80, 320, 220, 0);
}
