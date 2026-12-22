/* システムメニューの無い題名の欄のポップアップで、プロセスで最初に枠に触るのが SetWindowPos(SWP_FRAMECHANGED) のときの最後のエラーとメッセージ
 * (guest/oncecap.h)。 */
#include "oncecap.h"

static DWORD touch(HWND hwnd) {
    return (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, 0x37u);
}
