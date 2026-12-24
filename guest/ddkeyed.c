/* 32 ビットの面への、キー付きの転送のキーの読み方。 */
#include "ddkeyed.h"

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddkeyed: start\r\n");
    open_all(EX);
    for (k = 0; k < 3; k++) {
        keyed(&RGB565, &RGB32, &RGB32, k);
        keyed(&RGB555, &RGB32, &RGB32, k);
        keyed(&A1RGB5, &ARGB32, &RGB32, k);
    }
    end_all();
    put("ddkeyed: exit\r\n");
    ExitProcess(42);
}
