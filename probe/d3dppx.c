#include "d3dpre.h"
static const char *const SOURCES[] = {
    "#define A(A) A\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define x x\n#define A(x) x\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define x B\n#define B x\n#define A(x) x\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define B(x) x\n#define x B(1)\n#define A(x) B(x)\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(x) [x]\n#define x A(2)\nA(1) x\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(A,b) b\nA(1,2)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(A,b) A\nA(1,2)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(x) [x]\n#define x x\nA(1) x\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(x) #x\n#define x x\nA(1) x\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(A) #A\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
    "#define A(A) [A##1]\nA(1)\n#ifdef A\nq\n#else\nr\n#endif",
};
void entry(void) { DWORD i; out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < SOME(SOURCES); i++) { hex(i); flush(); preprocess(SOURCES[i], length(SOURCES[i]), "C:\\n", NULL, NULL, 3); flush(); }
    ExitProcess(42); }
