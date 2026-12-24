/* 16 ビットの面への、キー付きの転送のキーの読み方。 */
#include "ddkeyed.h"

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddkeyed16: start\r\n");
    open_all(EX);
    for (k = 0; k < 3; k++) {
        keyed(&RGB32, &RGB565, &RGB565, k);
        keyed(&ARGB32, &A1RGB5, &RGB565, k);
        keyed(&RGB555, &RGB555, &RGB565, k);
        keyed(&A1RGB5, &RGB565, &RGB565, k);
        keyed(&RGB565, &RGB555, &RGB565, k);
    }
    end_all();
    put("ddkeyed16: exit\r\n");
    ExitProcess(42);
}
