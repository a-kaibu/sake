# x86 の形式意味論 sail-x86 (MIT) の模型を C++ にして、driver.cpp とつないだ実行ファイル sail-step を作る (checks/x86-oracle の相手)。
#
#   cmake -S checks/sail-x86 -B checks/sail-x86/target -DCMAKE_BUILD_TYPE=Release
#   cmake --build checks/sail-x86/target --target sail-step --parallel
#
# 約 10 分かかる。g++ 13 以上と libgmp-dev が要る。
cmake_minimum_required(VERSION 3.24)
project(sail-step LANGUAGES C CXX)

include(FetchContent)
FetchContent_Declare(sail
    URL https://github.com/rems-project/sail/releases/download/0.20.1/sail-Linux-x86_64.tar.gz
    URL_HASH SHA256=aae38b01b582c0df8810d4fd5b2abb19c20bb91b5592deb42a5af443a1085855)
FetchContent_Declare(sail-x86
    GIT_REPOSITORY https://github.com/shina-lab/sail-x86
    GIT_TAG d457c8b266dccc788d9f382dcd42c069066773ae
    EXCLUDE_FROM_ALL)
FetchContent_MakeAvailable(sail)
# sail-x86 は Sail をこの名前の変数で探す。Sail は、隣に配られた z3 を PATH で探す。
set(SAIL_BIN ${CMAKE_COMMAND} -E env "PATH=${sail_SOURCE_DIR}/bin:$ENV{PATH}" "${sail_SOURCE_DIR}/bin/sail")
FetchContent_MakeAvailable(sail-x86)

add_executable(sail-step driver.cpp)
target_compile_features(sail-step PRIVATE cxx_std_23)
target_compile_options(sail-step PRIVATE -Wall -Wextra -Wno-sign-compare -Wno-unused)
set_target_properties(sail-step PROPERTIES INTERPROCEDURAL_OPTIMIZATION TRUE)
target_link_libraries(sail-step PRIVATE x86_model)
