/*
 * 描画の文脈の状態を変える関数の縦断シナリオ (opengl32 の「GDI Generic」)。
 *
 * 一行は、呼び出し、変わる名前を glGet の四つの型で読んだ語、誤りの順。続く表の見出しは関数の名前。
 * - 型の違う形 (glColor3b など) は、小さい数・大きい数・端の数を渡す。
 * - begin.*: glBegin と glEnd の間で同じ関数を呼んだときの誤り。
 * - plane.*: 切り取る面を、今の行列で目の座標にして読み返す。
 * - attrib.*: 組ごとに glPushAttrib・全ての組の値を変える・glPopAttrib。戻った名前だけを書く。
 */
#include "out.h"
#include "glcanvas.h"
#include "glread.h"

static void told(const char *call, const DWORD *names) {
    static Answer answer;
    put(call);
    put(" error=");
    put_hex(glGetError());
    put("\r\n");
    for (; *names != 0; names++) {
        read(*names, &answer);
        show(call, *names, &answer);
    }
}

#define TOLD(call, ...)                                 \
    do {                                                \
        static const DWORD names[] = {__VA_ARGS__, 0};  \
        call;                                           \
        told(#call, names);                             \
    } while (0)

#define REFUSED(call)                     \
    do {                                  \
        call;                             \
        put("begin " #call);              \
        put(before);                      \
        put_hex(errors());                \
        put("\r\n");                      \
    } while (0)

static void vertex_values(void) {
    static const signed char b1[] = {-128, -127, 64, -64};
    static const double d1[] = {1e300, -1e-300, 0.3333333333333333, 1.0};
    static const float f1[] = {1e30f, -1e-30f, 0.0f, 1.0f};
    static const int i1[] = {(int)0x80000000, -0x7FFFFFFF, 300000, -300000};
    static const short s1[] = {-32768, -32767, 300, -300};
    static const BYTE ub0[] = {0, 1, 3, 255};
    static const BYTE ub1[] = {128, 127, 254, 30};
    static const DWORD ui1[] = {0x80000000u, 0x7FFFFFFFu, 300000, 0xFFFFFF00u};
    static const WORD us1[] = {32768, 32767, 300, 65534};
    TOLD(glColor3b(0, 1, -1), 0xB00);
    TOLD(glColor3b(-128, -127, 64), 0xB00);
    TOLD(glColor3bv(b1), 0xB00);
    TOLD(glColor3d(0.1, -0.5, 1.5), 0xB00);
    TOLD(glColor3d(1e300, -1e-300, 0.3333333333333333), 0xB00);
    TOLD(glColor3dv(d1), 0xB00);
    TOLD(glColor3f(0.1f, -0.5f, 1.5f), 0xB00);
    TOLD(glColor3f(1e30f, -1e-30f, 0.0f), 0xB00);
    TOLD(glColor3fv(f1), 0xB00);
    TOLD(glColor3i(0, 1, -1), 0xB00);
    TOLD(glColor3i((int)0x80000000, -0x7FFFFFFF, 300000), 0xB00);
    TOLD(glColor3iv(i1), 0xB00);
    TOLD(glColor3s(0, 1, -1), 0xB00);
    TOLD(glColor3s(-32768, -32767, 300), 0xB00);
    TOLD(glColor3sv(s1), 0xB00);
    TOLD(glColor3ub(0, 1, 3), 0xB00);
    TOLD(glColor3ub(128, 127, 254), 0xB00);
    TOLD(glColor3ubv(ub1), 0xB00);
    TOLD(glColor3ui(0, 1, 3), 0xB00);
    TOLD(glColor3ui(0x80000000u, 0x7FFFFFFFu, 300000), 0xB00);
    TOLD(glColor3uiv(ui1), 0xB00);
    TOLD(glColor3us(0, 1, 3), 0xB00);
    TOLD(glColor3us(32768, 32767, 300), 0xB00);
    TOLD(glColor3usv(us1), 0xB00);
    TOLD(glColor4b(0, 1, -1, 127), 0xB00);
    TOLD(glColor4b(-128, -127, 64, -64), 0xB00);
    TOLD(glColor4bv(b1), 0xB00);
    TOLD(glColor4d(0.1, -0.5, 1.5, 0.668), 0xB00);
    TOLD(glColor4d(1e300, -1e-300, 0.3333333333333333, 1.0), 0xB00);
    TOLD(glColor4dv(d1), 0xB00);
    TOLD(glColor4f(0.1f, -0.5f, 1.5f, 0.668f), 0xB00);
    TOLD(glColor4f(1e30f, -1e-30f, 0.0f, 1.0f), 0xB00);
    TOLD(glColor4fv(f1), 0xB00);
    TOLD(glColor4i(0, 1, -1, 0x7FFFFFFF), 0xB00);
    TOLD(glColor4i((int)0x80000000, -0x7FFFFFFF, 300000, -300000), 0xB00);
    TOLD(glColor4iv(i1), 0xB00);
    TOLD(glColor4s(0, 1, -1, 32767), 0xB00);
    TOLD(glColor4s(-32768, -32767, 300, -300), 0xB00);
    TOLD(glColor4sv(s1), 0xB00);
    TOLD(glColor4ub(0, 1, 3, 255), 0xB00);
    TOLD(glColor4ub(128, 127, 254, 30), 0xB00);
    TOLD(glColor4ubv(ub1), 0xB00);
    TOLD(glColor4ui(0, 1, 3, 0xFFFFFFFFu), 0xB00);
    TOLD(glColor4ui(0x80000000u, 0x7FFFFFFFu, 300000, 0xFFFFFF00u), 0xB00);
    TOLD(glColor4uiv(ui1), 0xB00);
    TOLD(glColor4us(0, 1, 3, 65535), 0xB00);
    TOLD(glColor4us(32768, 32767, 300, 65534), 0xB00);
    TOLD(glColor4usv(us1), 0xB00);
    TOLD(glNormal3b(0, 1, -1), 0xB02);
    TOLD(glNormal3b(-128, -127, 64), 0xB02);
    TOLD(glNormal3bv(b1), 0xB02);
    TOLD(glNormal3d(0.1, -0.5, 1.5), 0xB02);
    TOLD(glNormal3d(1e300, -1e-300, 0.3333333333333333), 0xB02);
    TOLD(glNormal3dv(d1), 0xB02);
    TOLD(glNormal3f(0.1f, -0.5f, 1.5f), 0xB02);
    TOLD(glNormal3f(1e30f, -1e-30f, 0.0f), 0xB02);
    TOLD(glNormal3fv(f1), 0xB02);
    TOLD(glNormal3i(0, 1, -1), 0xB02);
    TOLD(glNormal3i((int)0x80000000, -0x7FFFFFFF, 300000), 0xB02);
    TOLD(glNormal3iv(i1), 0xB02);
    TOLD(glNormal3s(0, 1, -1), 0xB02);
    TOLD(glNormal3s(-32768, -32767, 300), 0xB02);
    TOLD(glNormal3sv(s1), 0xB02);
    TOLD(glIndexd(-0.5), 0xB01);
    TOLD(glIndexd(0.3333333333333333), 0xB01);
    TOLD(glIndexdv(d1), 0xB01);
    TOLD(glIndexf(-0.5f), 0xB01);
    TOLD(glIndexf(0.0f), 0xB01);
    TOLD(glIndexfv(f1), 0xB01);
    TOLD(glIndexi(1), 0xB01);
    TOLD(glIndexi(300000), 0xB01);
    TOLD(glIndexiv(i1), 0xB01);
    TOLD(glIndexs(1), 0xB01);
    TOLD(glIndexs(300), 0xB01);
    TOLD(glIndexsv(s1), 0xB01);
    TOLD(glIndexub(1), 0xB01);
    TOLD(glIndexub(254), 0xB01);
    TOLD(glIndexubv(ub1), 0xB01);
    TOLD(glEdgeFlag(0), 0xB43);
    TOLD(glEdgeFlag(2), 0xB43);
    TOLD(glEdgeFlagv(ub0), 0xB43);
    TOLD(glEdgeFlagv(ub1), 0xB43);
}

static void matrices(void) {
    static const float singles[] = {1.1f, 0.3f, 0.7f, 0.2f, 0.4f, 1.3f, 0.9f, 0.1f, 0.6f, 0.2f, 1.7f, 0.5f, 0.3f, 0.8f, 0.4f, 1.9f};
    static const double doubles[] = {1.1, 0.3, 0.7, 0.2, 0.4, 1.3, 0.9, 0.1, 0.6, 0.2, 1.7, 0.5, 0.3, 0.8, 0.4, 1e300};
    static const DWORD modes[] = {0x1700, 0x1701, 0x1702};
    DWORD m;
    DWORD i;
    TOLD(glMatrixMode(0x1703), 0xBA0);
    for (m = 0; m < 3; m++) {
        TOLD(glMatrixMode(modes[m]), 0xBA0);
        TOLD(glLoadMatrixf(singles), 0xBA6, 0xBA7, 0xBA8);
        TOLD(glPushMatrix(), 0xBA3, 0xBA4, 0xBA5);
        TOLD(glMultMatrixf(singles), 0xBA6, 0xBA7, 0xBA8);
        TOLD(glPopMatrix(), 0xBA6, 0xBA7, 0xBA8, 0xBA3, 0xBA4, 0xBA5);
        TOLD(glPopMatrix(), 0xBA3, 0xBA4, 0xBA5);
        for (i = 0; i < 40; i++) {
            glPushMatrix();
        }
        TOLD(glPushMatrix(), 0xBA3, 0xBA4, 0xBA5);
        for (i = 0; i < 40; i++) {
            glPopMatrix();
        }
        TOLD(glLoadIdentity(), 0xBA6, 0xBA7, 0xBA8);
    }
    glMatrixMode(0x1700);
    TOLD(glLoadMatrixd(doubles), 0xBA6);
    TOLD(glLoadMatrixf(singles), 0xBA6);
    TOLD(glMultMatrixd(doubles), 0xBA6);
    glLoadMatrixf(singles);
    TOLD(glTranslatef(0.1f, -2.5f, 1000.3f), 0xBA6);
    TOLD(glTranslated(0.1, -2.5, 1000.3), 0xBA6);
    TOLD(glScalef(0.1f, -2.5f, 0.0f), 0xBA6);
    glLoadMatrixf(singles);
    TOLD(glScaled(0.1, -2.5, 1000.3), 0xBA6);
    glLoadMatrixf(singles);
    TOLD(glRotatef(30.0f, 1.0f, 2.0f, 3.0f), 0xBA6);
    TOLD(glRotatef(30.0f, 0.0f, 0.0f, 0.0f), 0xBA6);
    glLoadIdentity();
    TOLD(glRotatef(90.0f, 0.0f, 0.0f, 1.0f), 0xBA6);
    TOLD(glRotated(-45.5, 0.0, 2.0, 0.0), 0xBA6);
    TOLD(glRotated(1000.25, 1.0, 0.0, 0.0), 0xBA6);
    glLoadIdentity();
    TOLD(glOrtho(0.0, 640.0, 480.0, 0.0, -1.0, 1.0), 0xBA6);
    TOLD(glOrtho(1.0, 1.0, 0.0, 1.0, -1.0, 1.0), 0xBA6);
    TOLD(glOrtho(0.0, 1.0, 2.0, 2.0, -1.0, 1.0), 0xBA6);
    TOLD(glOrtho(0.0, 1.0, 0.0, 1.0, 3.0, 3.0), 0xBA6);
    glLoadIdentity();
    TOLD(glFrustum(-0.3, 0.4, -0.5, 0.7, 0.1, 100.0), 0xBA6);
    TOLD(glFrustum(-0.3, 0.4, -0.5, 0.7, 0.0, 100.0), 0xBA6);
    TOLD(glFrustum(-0.3, 0.4, -0.5, 0.7, 1.0, -100.0), 0xBA6);
    TOLD(glFrustum(0.4, 0.4, -0.5, 0.7, 1.0, 100.0), 0xBA6);
    TOLD(glFrustum(-0.3, 0.4, -0.5, 0.7, 1.0, 1.0), 0xBA6);
    glLoadIdentity();
}

static const float singles[] = {0.941f, 1.5f, -0.25f, 0.668f};
static const int integers[] = {0, 0x7FFFFFFF, (int)0x80000000, 5};

static void fragments(void) {
    TOLD(glHint(0xC50, 0x1102), 0xC50);
    TOLD(glHint(0xC54, 0x1101), 0xC54);
    TOLD(glHint(0xC55, 0x1100), 0xC54);
    TOLD(glHint(0xC50, 0x1103), 0xC50);
    TOLD(glViewport(-3, 4, 50, 60), 0xBA2);
    TOLD(glViewport(1, 2, 20000, 30000), 0xBA2);
    TOLD(glViewport(0, 0, -1, 5), 0xBA2);
    TOLD(glViewport(0, 0, 5, -1), 0xBA2);
    TOLD(glScissor(-3, 4, 50, 60), 0xC10);
    TOLD(glScissor(1, 2, 20000, 30000), 0xC10);
    TOLD(glScissor(0, 0, -1, 5), 0xC10);
    TOLD(glDepthRange(0.25, 0.3), 0xB70);
    TOLD(glDepthRange(3.0, -1.0), 0xB70);
    TOLD(glCullFace(0x404), 0xB45);
    TOLD(glCullFace(0x408), 0xB45);
    TOLD(glCullFace(0x407), 0xB45);
    TOLD(glFrontFace(0x900), 0xB46);
    TOLD(glFrontFace(0x902), 0xB46);
    TOLD(glPolygonMode(0x404, 0x1B01), 0xB40);
    TOLD(glPolygonMode(0x405, 0x1B00), 0xB40);
    TOLD(glPolygonMode(0x408, 0x1B02), 0xB40);
    TOLD(glPolygonMode(0x408, 0x1B03), 0xB40);
    TOLD(glPolygonMode(0x409, 0x1B00), 0xB40);
    TOLD(glPolygonOffset(1.5f, -2.5f), 0x8038, 0x2A00);
    TOLD(glLineWidth(2.25f), 0xB21);
    TOLD(glLineWidth(0.0f), 0xB21);
    TOLD(glLineWidth(-1.0f), 0xB21);
    TOLD(glLineWidth(100.0f), 0xB21);
    TOLD(glLineStipple(3, 0xAAAA), 0xB25, 0xB26);
    TOLD(glLineStipple(0, 1), 0xB25, 0xB26);
    TOLD(glLineStipple(256, 0xFFFF), 0xB25, 0xB26);
    TOLD(glPointSize(2.25f), 0xB11);
    TOLD(glPointSize(0.0f), 0xB11);
    TOLD(glPointSize(100.0f), 0xB11);
    TOLD(glShadeModel(0x1D00), 0xB54);
    TOLD(glShadeModel(0x1D02), 0xB54);
    TOLD(glAlphaFunc(0x204, 0.3f), 0xBC1, 0xBC2);
    TOLD(glAlphaFunc(0x205, 3.0f), 0xBC1, 0xBC2);
    TOLD(glAlphaFunc(0x208, 0.0f), 0xBC1, 0xBC2);
    TOLD(glBlendFunc(0x302, 0x303), 0xBE0, 0xBE1);
    TOLD(glBlendFunc(0x308, 0x301), 0xBE0, 0xBE1);
    TOLD(glBlendFunc(0x300, 1), 0xBE0, 0xBE1);
    TOLD(glBlendFunc(1, 0x306), 0xBE0, 0xBE1);
    TOLD(glBlendFunc(1, 0x308), 0xBE0, 0xBE1);
    TOLD(glLogicOp(0x1506), 0xBF0);
    TOLD(glLogicOp(0x1510), 0xBF0);
    TOLD(glColorMask(0, 1, 2, 0xFF), 0xC23);
    TOLD(glIndexMask(0xF0F0F0F0u), 0xC21);
    TOLD(glClearColor(0.1f, -1.0f, 2.0f, 0.5f), 0xC22);
    TOLD(glClearIndex(3.7f), 0xC20);
    TOLD(glClearIndex(-300.0f), 0xC20);
    TOLD(glClearDepth(0.3), 0xB73);
    TOLD(glClearDepth(-3.0), 0xB73);
    TOLD(glClearDepth(3.0), 0xB73);
    TOLD(glClearStencil(0x1FF), 0xB91);
    TOLD(glClearStencil(-2), 0xB91);
    TOLD(glClearAccum(0.1f, -3.0f, 3.0f, -0.5f), 0xB80);
    TOLD(glDepthFunc(0x203), 0xB74);
    TOLD(glDepthFunc(0x1FF), 0xB74);
    TOLD(glDepthMask(0), 0xB72);
    TOLD(glDepthMask(2), 0xB72);
    TOLD(glStencilFunc(0x202, 5, 0xF), 0xB92, 0xB93, 0xB97);
    TOLD(glStencilFunc(0x201, -5, 0x1FF), 0xB92, 0xB93, 0xB97);
    TOLD(glStencilFunc(0x201, 0x1FF, 0xFFFFFFFFu), 0xB92, 0xB93, 0xB97);
    TOLD(glStencilFunc(0x208, 1, 1), 0xB92, 0xB93, 0xB97);
    TOLD(glStencilOp(0x1E01, 0x1E02, 0x150A), 0xB94, 0xB95, 0xB96);
    TOLD(glStencilOp(0, 0x1E03, 0x1E04), 0xB94, 0xB95, 0xB96);
    TOLD(glStencilMask(0x1F5), 0xB98);
    TOLD(glLightModelf(0xB51, 0.25f), 0xB51);
    TOLD(glLightModeli(0xB52, 5), 0xB52);
    TOLD(glLightModelf(0xB53, 0.5f), 0xB53);
    TOLD(glLightModeli(0xB53, 1), 0xB53);
    TOLD(glLightModelf(0xB54, 0.5f), 0xB53);
    TOLD(glFogf(0xB65, 9729.0f), 0xB65);
    TOLD(glFogf(0xB65, 2048.75f), 0xB65);
    TOLD(glFogi(0xB65, 0x801), 0xB65);
    TOLD(glFogi(0xB65, 0x802), 0xB65);
    TOLD(glFogf(0xB62, 0.35f), 0xB62);
    TOLD(glFogf(0xB62, -0.35f), 0xB62);
    TOLD(glFogi(0xB63, -7), 0xB63);
    TOLD(glFogf(0xB64, 1e9f), 0xB64);
    TOLD(glFogf(0xB61, 3.5f), 0xB61);
    TOLD(glFogf(0xB66, 0.5f), 0xB66);
    TOLD(glFogi(0xB67, 1), 0xB66);
    TOLD(glFogfv(0xB66, singles), 0xB66);
    TOLD(glFogiv(0xB66, integers), 0xB66);
    TOLD(glFogfv(0xB62, singles), 0xB62);
    TOLD(glFogiv(0xB64, integers), 0xB64);
    TOLD(glPixelStoref(0xCF2, 2.5f), 0xCF2);
    TOLD(glPixelStoref(0xCF3, -0.5f), 0xCF3);
    TOLD(glPixelStoref(0xCF0, 0.25f), 0xCF0);
    TOLD(glPixelStoref(0xCF1, 0.5f), 0xCF1);
    TOLD(glPixelStorei(0xCF4, 7), 0xCF4);
    TOLD(glPixelStorei(0xCF4, -1), 0xCF4);
    TOLD(glPixelStorei(0xCF5, 8), 0xCF5);
    TOLD(glPixelStorei(0xCF5, 3), 0xCF5);
    TOLD(glPixelStorei(0xCF6, 1), 0xCF5);
    TOLD(glPixelStorei(0xD00, 5), 0xD00);
    TOLD(glPixelStorei(0xD01, -1), 0xD01);
    TOLD(glPixelStoref(0xD02, 1e30f), 0xD02);
    TOLD(glPixelStorei(0xD05, 2), 0xD05);
    TOLD(glPixelTransferf(0xD10, 0.25f), 0xD10);
    TOLD(glPixelTransferi(0xD11, 1), 0xD11);
    TOLD(glPixelTransferf(0xD12, -2.75f), 0xD12);
    TOLD(glPixelTransferf(0xD12, 2.5f), 0xD12);
    TOLD(glPixelTransferi(0xD13, -9), 0xD13);
    TOLD(glPixelTransferf(0xD13, 1e30f), 0xD13);
    TOLD(glPixelTransferf(0xD14, 0.5f), 0xD14);
    TOLD(glPixelTransferf(0xD15, -0.5f), 0xD15);
    TOLD(glPixelTransferi(0xD18, 2), 0xD18);
    TOLD(glPixelTransferf(0xD19, 0.1f), 0xD19);
    TOLD(glPixelTransferf(0xD1A, 0.2f), 0xD1A);
    TOLD(glPixelTransferf(0xD1B, 0.3f), 0xD1B);
    TOLD(glPixelTransferf(0xD1C, 0.4f), 0xD1C);
    TOLD(glPixelTransferf(0xD1D, 0.6f), 0xD1D);
    TOLD(glPixelTransferf(0xD1E, 0.7f), 0xD1E);
    TOLD(glPixelTransferf(0xD1F, 0.8f), 0xD1F);
    TOLD(glPixelTransferf(0xD16, 1.0f), 0xD16);
    TOLD(glPixelZoom(2.5f, -1.25f), 0xD16, 0xD17);
    TOLD(glColorMaterial(0x404, 0x1201), 0xB55, 0xB56);
    TOLD(glColorMaterial(0x405, 0x1602), 0xB55, 0xB56);
    TOLD(glColorMaterial(0x406, 0x1201), 0xB55, 0xB56);
    TOLD(glColorMaterial(0x404, 0x1601), 0xB55, 0xB56);
}

static void scalars(void) {
    static const DWORD lights[] = {0x4000, 0x4007, 0x4008};
    static const float numbers[] = {0.0f, 45.5f, 90.5f, 128.0f, 180.0f, 200.0f, -0.5f};
    DWORD i;
    DWORD k;
    DWORD name;
    for (i = 0; i < 3; i++) {
        for (name = 0x1204; name <= 0x120A; name++) {
            for (k = 0; k < 7; k++) {
                float single = -1.0f;
                int integer = -1;
                put("light ");
                put_hex(lights[i]);
                put(" ");
                put_hex(name);
                glLightf(lights[i], name, numbers[k]);
                put(" ");
                put_hex(glGetError());
                if (name > 0x1204) {
                    glGetLightfv(lights[i], name, &single);
                }
                put(" ");
                put_hex(word(&single, 0));
                glLighti(lights[i], name, (int)numbers[k]);
                put(" ");
                put_hex(glGetError());
                if (name > 0x1204) {
                    glGetLightiv(lights[i], name, &integer);
                }
                put(" ");
                put_hex((DWORD)integer);
                glGetError();
                put("\r\n");
            }
        }
    }
    for (i = 0x403; i <= 0x409; i++) {
        for (name = 0x1600; name <= 0x1603; name++) {
            for (k = 0; k < 7; k += 2) {
                float single[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
                put("material ");
                put_hex(i);
                put(" ");
                put_hex(name);
                glMaterialf(i, name, numbers[k]);
                put(" ");
                put_hex(glGetError());
                glMateriali(i, name, (int)numbers[k]);
                put(" ");
                put_hex(glGetError());
                glGetMaterialfv(0x404, name, single);
                put(" ");
                put_hex(word(single, 0));
                glGetMaterialfv(0x405, name, single);
                put(" ");
                put_hex(word(single, 0));
                put("\r\n");
                glGetError();
            }
        }
    }
}

/* 今の色が材質を追うのは、glColorMaterial と GL_COLOR_MATERIAL のどれを変えたときか。 */
static void tracked(const char *when) {
    static const DWORD names[] = {0x1200, 0x1201, 0x1202, 0x1600};
    DWORD face;
    DWORD i;
    DWORD k;
    for (face = 0x404; face <= 0x405; face++) {
        for (i = 0; i < 4; i++) {
            float color[4];
            glGetMaterialfv(face, names[i], color);
            put(when);
            put(" ");
            put_hex(face);
            put(" ");
            put_hex(names[i]);
            for (k = 0; k < 4; k++) {
                put(" ");
                put_hex(word(color, k));
            }
            put("\r\n");
        }
    }
    line("tracked.error", glGetError());
}

static void tracking(void) {
    static const float red[] = {0.9f, 0.1f, 0.2f, 0.3f};
    glColorMaterial(0x408, 0x1602);
    glColor4f(0.1f, 0.2f, 0.3f, 0.4f);
    tracked("off");
    glEnable(0xB57);
    tracked("enabled");
    glColor3ub(3, 30, 200);
    tracked("color");
    glColorMaterial(0x404, 0x1600);
    tracked("selected");
    glColor4f(0.668f, 2.0f, -1.0f, 0.941f);
    tracked("emission");
    glMaterialfv(0x408, 0x1600, red);
    glMaterialfv(0x408, 0x1602, red);
    tracked("set");
    glPushAttrib(0x40);
    glColor4f(0.5f, 0.5f, 0.5f, 0.5f);
    glPopAttrib();
    tracked("popped");
    glDisable(0xB57);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    tracked("disabled");
}

static void planes(void) {
    static const double plane[] = {0.1, 2.0, -3.0, 0.5};
    static const float turn[] = {1.1f, 0.3f, 0.7f, 0.2f, 0.4f, 1.3f, 0.9f, 0.1f, 0.6f, 0.2f, 1.7f, 0.5f, 0.3f, 0.8f, 0.4f, 1.9f};
    static const float flat[] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
    DWORD i;
    DWORD k;
    for (i = 0; i < 9; i++) {
        double got[4] = {9.0, 9.0, 9.0, 9.0};
        DWORD which = i < 7 ? 0x3000 + i : 0x3000;
        if (i == 1) {
            glTranslatef(0.1f, 0.2f, 0.3f);
        } else if (i == 2) {
            glRotatef(30.0f, 1.0f, 2.0f, 3.0f);
        } else if (i == 3) {
            glLoadMatrixf(turn);
        } else if (i == 7) {
            glLoadMatrixf(flat);
        } else if (i == 8) {
            glLoadIdentity();
        }
        glClipPlane(which, plane);
        put("plane ");
        put_hex(i);
        put(" ");
        put_hex(glGetError());
        glGetClipPlane(which, got);
        for (k = 0; k < 8; k++) {
            put(" ");
            put_hex(word(got, k ^ 1));
        }
        put(" ");
        put_hex(glGetError());
        put("\r\n");
    }
}

static DWORD capabilities[0x100];

static void caps(void) {
    static const DWORD starts[] = {0xB10, 0xD80, 0x2A00, 0x3000, 0x4000, 0x8030, 0x8070};
    static const DWORD counts[] = {0x160, 0x64, 4, 10, 10, 10, 10};
    DWORD r;
    DWORD i;
    DWORD known = 0;
    for (r = 0; r < 7; r++) {
        for (i = 0; i < counts[r]; i++) {
            DWORD cap = starts[r] + i;
            DWORD before = glIsEnabled(cap);
            if (glGetError() != 0) {
                glEnable(cap);
                glDisable(cap);
                if (glGetError() != 0x500) {
                    put("odd ");
                    put_hex(cap);
                    put("\r\n");
                }
                continue;
            }
            capabilities[known++] = cap;
            put("cap ");
            put_hex(cap);
            put(" ");
            put_hex(before);
            glEnable(cap);
            put(" ");
            put_hex(glIsEnabled(cap));
            put(" ");
            put_hex(glGetError());
            glDisable(cap);
            put(" ");
            put_hex(glIsEnabled(cap));
            put(" ");
            put_hex(glGetError());
            put("\r\n");
        }
    }
    line("caps", known);
}

static const DWORD kept[] = {0xB00, 0xB01, 0xB02, 0xB11, 0xB21, 0xB25, 0xB26, 0xB40, 0xB43, 0xB45, 0xB46, 0xB51, 0xB52, 0xB53, 0xB54, 0xB55, 0xB56,
                             0xB61, 0xB62, 0xB63, 0xB64, 0xB65, 0xB66, 0xB70, 0xB72, 0xB73, 0xB74, 0xB80, 0xB91, 0xB92, 0xB93, 0xB94, 0xB95, 0xB96,
                             0xB97, 0xB98, 0xBA0, 0xBA2, 0xBC1, 0xBC2, 0xBE0, 0xBE1, 0xBF0, 0xC01, 0xC02, 0xC10, 0xC20, 0xC21, 0xC22, 0xC23, 0xC50,
                             0xC54, 0xCF2, 0xD05, 0xD10, 0xD12, 0xD14, 0xD16, 0xD1E, 0x8038, 0x2A00};

static void change(int round) {
    float f = round == 0 ? 0.25f : 0.75f;
    glColor4f(f, f, f, f);
    glIndexf(f);
    glNormal3f(f, f, f);
    glPointSize(f);
    glLineWidth(f);
    glLineStipple(round + 2, (WORD)(round + 7));
    glPolygonMode(0x408, 0x1B00 + (DWORD)round);
    glEdgeFlag((BYTE)round);
    glCullFace(0x404 + (DWORD)round);
    glFrontFace(0x900 + (DWORD)round);
    glLightModeli(0xB51, round);
    glLightModeli(0xB52, round);
    glShadeModel(0x1D00 + (DWORD)round);
    glColorMaterial(0x404 + (DWORD)round, 0x1200 + (DWORD)round);
    glFogf(0xB61, f);
    glFogf(0xB62, f);
    glFogf(0xB63, f);
    glFogf(0xB64, f);
    glFogi(0xB65, 0x800 + round);
    glDepthRange(f, f);
    glDepthMask((BYTE)round);
    glClearDepth(f);
    glDepthFunc(0x200 + (DWORD)round);
    glClearAccum(f, f, f, f);
    glClearStencil(round);
    glStencilFunc(0x200 + (DWORD)round, round, (DWORD)round);
    glStencilOp(0x1E00 + (DWORD)round, 0x1E00 + (DWORD)round, 0x1E00 + (DWORD)round);
    glStencilMask((DWORD)round);
    glMatrixMode(0x1700 + (DWORD)round);
    glViewport(round, round, round, round);
    glAlphaFunc(0x200 + (DWORD)round, f);
    glBlendFunc((DWORD)round, (DWORD)round);
    glLogicOp(0x1500 + (DWORD)round);
    glDrawBuffer(round == 0 ? 0 : 0x404);
    glReadBuffer(round == 0 ? 0x400 : 0x404);
    glScissor(round, round, round, round);
    glClearIndex(f);
    glIndexMask((DWORD)round);
    glClearColor(f, f, f, f);
    glColorMask((BYTE)round, (BYTE)round, (BYTE)round, (BYTE)round);
    glHint(0xC50, 0x1100 + (DWORD)round);
    glHint(0xC54, 0x1100 + (DWORD)round);
    glPixelStorei(0xCF2, round);
    glPixelStorei(0xD05, 1 + round);
    glPixelTransferi(0xD10, round);
    glPixelTransferi(0xD12, round);
    glPixelTransferf(0xD14, f);
    glPixelZoom(f, f);
    glPixelTransferf(0xD1E, f);
    glPolygonOffset(f, f);
}

static void attributes(void) {
    static Answer before[sizeof kept / sizeof kept[0]];
    static BYTE on[0x100];
    static Answer after;
    DWORD bit;
    DWORD i;
    for (i = 0; capabilities[i] != 0; i++) {
        glDisable(capabilities[i]);
    }
    change(0);
    line("change.error", glGetError());
    for (i = 0; i < sizeof kept / sizeof kept[0]; i++) {
        read(kept[i], &before[i]);
    }
    for (bit = 0; bit <= 32; bit++) {
        change(0);
        glPushAttrib(bit == 32 ? 0xFFFFFFFFu : 1u << bit);
        change(1);
        for (i = 0; capabilities[i] != 0; i++) {
            glEnable(capabilities[i]);
        }
        glPopAttrib();
        put("attrib ");
        put_hex(bit);
        for (i = 0; i < sizeof kept / sizeof kept[0]; i++) {
            read(kept[i], &after);
            if (same(&after, &before[i])) {
                put(" ");
                put_hex(kept[i]);
            }
        }
        put(" caps");
        for (i = 0; capabilities[i] != 0; i++) {
            on[i] = glIsEnabled(capabilities[i]);
            if (!on[i]) {
                put(" ");
                put_hex(capabilities[i]);
            }
            glDisable(capabilities[i]);
        }
        put(" error=");
        put_hex(glGetError());
        put("\r\n");
    }
    change(1);
    TOLD(glPopAttrib(), 0xBB0);
    for (i = 0; i < 16; i++) {
        glPushAttrib(1);
    }
    TOLD(glPushAttrib(1), 0xBB0);
    for (i = 0; i < 16; i++) {
        glPopAttrib();
    }
    TOLD(glPopAttrib(), 0xBB0);
}

/* 中で起きた誤りは glEnd の後の glGetError が答える。 */
static DWORD errors(void) {
    glEnd();
    return glGetError();
}

static void begin(void) {
    static const char before[] = " ";
    static float turn[] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static double wide[] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    DWORD mode;
    for (mode = 9; mode <= 11; mode++) {
        glBegin(mode);
        glEnd();
        line("mode", glGetError());
    }
    glBegin(4);
    REFUSED(glBegin(0));
    glBegin(4);
    REFUSED(glFlush());
    glBegin(4);
    REFUSED(glFinish());
    glBegin(4);
    REFUSED(glEnable(0xB71));
    glBegin(4);
    REFUSED(glDisable(0xB71));
    glBegin(4);
    REFUSED(glPushAttrib(1));
    glBegin(4);
    REFUSED(glPopAttrib());
    glBegin(4);
    REFUSED(glDrawBuffer(0x404));
    glBegin(4);
    REFUSED(glReadBuffer(0x404));
    glBegin(4);
    REFUSED(glPushMatrix());
    glBegin(4);
    REFUSED(glPopMatrix());
    glBegin(4);
    REFUSED(glLoadIdentity());
    glBegin(4);
    REFUSED(glMatrixMode(0x1700));
    glBegin(4);
    REFUSED(glMultMatrixf(turn));
    glBegin(4);
    REFUSED(glLoadMatrixf(turn));
    glBegin(4);
    REFUSED(glLoadMatrixd(wide));
    glBegin(4);
    REFUSED(glMultMatrixd(wide));
    glBegin(4);
    REFUSED(glTranslatef(1, 1, 1));
    glBegin(4);
    REFUSED(glTranslated(1, 1, 1));
    glBegin(4);
    REFUSED(glScalef(1, 1, 1));
    glBegin(4);
    REFUSED(glScaled(1, 1, 1));
    glBegin(4);
    REFUSED(glRotatef(1, 1, 1, 1));
    glBegin(4);
    REFUSED(glRotated(1, 1, 1, 1));
    glBegin(4);
    REFUSED(glOrtho(0, 1, 0, 1, 0, 1));
    glBegin(4);
    REFUSED(glFrustum(0, 1, 0, 1, 1, 2));
    glBegin(4);
    REFUSED(glLightf(0x4000, 0x1205, 1));
    glBegin(4);
    REFUSED(glLighti(0x4000, 0x1205, 1));
    glBegin(4);
    REFUSED(glLightfv(0x4000, 0x1200, singles));
    glBegin(4);
    REFUSED(glLightiv(0x4000, 0x1200, integers));
    glBegin(4);
    REFUSED(glLightModelf(0xB51, 1));
    glBegin(4);
    REFUSED(glLightModeli(0xB51, 1));
    glBegin(4);
    REFUSED(glLightModelfv(0xB53, singles));
    glBegin(4);
    REFUSED(glLightModeliv(0xB53, integers));
    glBegin(4);
    REFUSED(glMaterialf(0x404, 0x1601, 1));
    glBegin(4);
    REFUSED(glMateriali(0x404, 0x1601, 1));
    glBegin(4);
    REFUSED(glMaterialfv(0x404, 0x1200, singles));
    glBegin(4);
    REFUSED(glMaterialiv(0x404, 0x1200, integers));
    glBegin(4);
    REFUSED(glMaterialf(0x404, 0x1600, 1));
    glBegin(4);
    REFUSED(glColorMaterial(0x404, 0x1200));
    glBegin(4);
    REFUSED(glFogfv(0xB66, singles));
    glBegin(4);
    REFUSED(glFogiv(0xB66, integers));
    glBegin(4);
    REFUSED(glPixelStoref(0xCF2, 1));
    glBegin(4);
    REFUSED(glPixelStorei(0xCF2, 1));
    glBegin(4);
    REFUSED(glClipPlane(0x3000, wide));
    glBegin(4);
    REFUSED(glGetClipPlane(0x3000, wide));
    glBegin(4);
    REFUSED(glColor3f(0.5f, 0.5f, 0.5f));
    glBegin(4);
    REFUSED(glNormal3f(1, 0, 0));
    glBegin(4);
    REFUSED(glIndexi(3));
    glBegin(4);
    REFUSED(glEdgeFlag(1));
    glBegin(4);
    REFUSED(glHint(0xC50, 0x1102));
    glBegin(4);
    REFUSED(glViewport(-3, 4, 50, 60));
    glBegin(4);
    REFUSED(glScissor(-3, 4, 50, 60));
    glBegin(4);
    REFUSED(glDepthRange(0.25, 0.3));
    glBegin(4);
    REFUSED(glCullFace(0x404));
    glBegin(4);
    REFUSED(glFrontFace(0x900));
    glBegin(4);
    REFUSED(glPolygonMode(0x404, 0x1B01));
    glBegin(4);
    REFUSED(glPolygonOffset(1.5f, -2.5f));
    glBegin(4);
    REFUSED(glLineWidth(2.25f));
    glBegin(4);
    REFUSED(glLineStipple(3, 0xAAAA));
    glBegin(4);
    REFUSED(glPointSize(2.25f));
    glBegin(4);
    REFUSED(glShadeModel(0x1D00));
    glBegin(4);
    REFUSED(glAlphaFunc(0x204, 0.3f));
    glBegin(4);
    REFUSED(glBlendFunc(0x302, 0x303));
    glBegin(4);
    REFUSED(glLogicOp(0x1506));
    glBegin(4);
    REFUSED(glColorMask(0, 1, 2, 0xFF));
    glBegin(4);
    REFUSED(glIndexMask(0xF0F0F0F0u));
    glBegin(4);
    REFUSED(glClearColor(0.1f, -1.0f, 2.0f, 0.5f));
    glBegin(4);
    REFUSED(glClearIndex(3.7f));
    glBegin(4);
    REFUSED(glClearDepth(0.3));
    glBegin(4);
    REFUSED(glClearStencil(0x1FF));
    glBegin(4);
    REFUSED(glClearAccum(0.1f, -3.0f, 3.0f, -0.5f));
    glBegin(4);
    REFUSED(glDepthFunc(0x203));
    glBegin(4);
    REFUSED(glDepthMask(0));
    glBegin(4);
    REFUSED(glStencilFunc(0x202, 5, 0xF));
    glBegin(4);
    REFUSED(glStencilOp(0x1E01, 0x1E02, 0x150A));
    glBegin(4);
    REFUSED(glStencilMask(0x1F5));
    glBegin(4);
    REFUSED(glFogf(0xB65, 9729.0f));
    glBegin(4);
    REFUSED(glFogi(0xB65, 0x801));
    glBegin(4);
    REFUSED(glPixelTransferf(0xD10, 0.25f));
    glBegin(4);
    REFUSED(glPixelTransferi(0xD11, 1));
    glBegin(4);
    REFUSED(glPixelZoom(2.5f, -1.25f));
    TOLD(glMatrixMode(0x1700), 0xBA0, 0xBA6, 0xB00, 0xB02);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    HDC dc;
    HGLRC context;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_dib(32, 16, 16, &bitmap);
    /* import に書かれた opengl32 が載っていて、まだ SetPixelFormat を呼んでいないとき。 */
    SetLastError(0x1234);
    line("early", (DWORD)GetPixelFormat(dc));
    line("early.error", GetLastError());
    DescribePixelFormat(dc, 1, sizeof want, &want);
    line("set", (DWORD)SetPixelFormat(dc, 1, &want));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    vertex_values();
    matrices();
    fragments();
    scalars();
    planes();
    tracking();
    caps();
    attributes();
    begin();
    wglMakeCurrent(NULL, NULL);
    line("delete", (DWORD)wglDeleteContext(context));
    put("glset: exit\r\n");
    ExitProcess(42);
}
