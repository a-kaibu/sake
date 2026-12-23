/*
 * PNG の初めての写しが最後のエラーを 0 にする時の測定: 画素を広げる置き場を取る PNG が、それまでに同時に生きていた数を超えるときだけ。
 * ファイルは wicfiles.h。
 */
#include "wicfile.h"
#include "wicfiles.h"

/* files の番号。 */
#define PNG 3
#define PLAIN 4

/* number 番のファイルを作り、一画素を写した絵。 */
static void *copied(DWORD number) {
    static const WICRECT one = {0, 0, 1, 1};
    unsigned char pixels[4];
    void *decoder, *frame = NULL;
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    put(files[number].name);
    put("\r\n");
    decoder = decoder_of(small + at, files[number].size);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    SetLastError(MARK);
    show("  copy", CALL4(frame, COPY_PIXELS, &one, 4, 4, pixels));
    SetLastError(MARK);
    show("  again", CALL4(frame, COPY_PIXELS, &one, 4, 4, pixels));
    RELEASE(decoder);
    return frame;
}

void entry(void) {
    void *a, *b, *c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    put("one\r\n");
    line("  release", RELEASE(copied(PNG)));
    line("  release", RELEASE(copied(PNG)));
    line("  release", RELEASE(copied(PLAIN)));
    put("two\r\n");
    a = copied(PNG);
    line("  release", RELEASE(copied(PNG)));
    line("  release", RELEASE(copied(PNG)));
    b = copied(PLAIN);
    c = copied(PLAIN);
    RELEASE(a);
    RELEASE(b);
    RELEASE(c);
    put("three\r\n");
    copied(PNG);
    copied(PLAIN);
    copied(PNG);
    copied(PNG);
    RELEASE(wic);
    ExitProcess(42);
}
