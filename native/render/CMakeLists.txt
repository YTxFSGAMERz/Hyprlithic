cmake_minimum_required(VERSION 3.22)
project(hyprlithic_render LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(ENABLE_ASAN "Enable AddressSanitizer and UndefinedBehaviorSanitizer" OFF)

find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
pkg_check_modules(WAYLAND_EGL    REQUIRED IMPORTED_TARGET wayland-egl)
pkg_check_modules(EGL            REQUIRED IMPORTED_TARGET egl)
pkg_check_modules(GLESV2         REQUIRED IMPORTED_TARGET glesv2)
pkg_check_modules(PANGOCAIRO     REQUIRED IMPORTED_TARGET pangocairo)
pkg_check_modules(FONTCONFIG     REQUIRED IMPORTED_TARGET fontconfig)

find_program(WAYLAND_SCANNER wayland-scanner REQUIRED)

set(PROTO_DIR "${CMAKE_CURRENT_BINARY_DIR}/protocols")
file(MAKE_DIRECTORY "${PROTO_DIR}")

set(LAYER_SHELL_XML "${CMAKE_CURRENT_SOURCE_DIR}/protocols/wlr-layer-shell-unstable-v1.xml")
set(SCREENCOPY_XML "${CMAKE_CURRENT_SOURCE_DIR}/protocols/wlr-screencopy-unstable-v1.xml")
set(XDG_SHELL_XML "/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml")

add_custom_command(
    OUTPUT "${PROTO_DIR}/xdg-shell-client-protocol.h" "${PROTO_DIR}/xdg-shell-protocol.c"
    COMMAND "${WAYLAND_SCANNER}" client-header "${XDG_SHELL_XML}" "${PROTO_DIR}/xdg-shell-client-protocol.h"
    COMMAND "${WAYLAND_SCANNER}" private-code  "${XDG_SHELL_XML}" "${PROTO_DIR}/xdg-shell-protocol.c"
    DEPENDS "${XDG_SHELL_XML}"
)

add_custom_command(
    OUTPUT "${PROTO_DIR}/wlr-layer-shell-unstable-v1-client-protocol.h" "${PROTO_DIR}/wlr-layer-shell-unstable-v1-protocol.c"
    COMMAND "${WAYLAND_SCANNER}" client-header "${LAYER_SHELL_XML}" "${PROTO_DIR}/wlr-layer-shell-unstable-v1-client-protocol.h"
    COMMAND "${WAYLAND_SCANNER}" private-code  "${LAYER_SHELL_XML}" "${PROTO_DIR}/wlr-layer-shell-unstable-v1-protocol.c"
    DEPENDS "${LAYER_SHELL_XML}"
)

add_custom_command(
    OUTPUT "${PROTO_DIR}/wlr-screencopy-unstable-v1-client-protocol.h" "${PROTO_DIR}/wlr-screencopy-unstable-v1-protocol.c"
    COMMAND "${WAYLAND_SCANNER}" client-header "${SCREENCOPY_XML}" "${PROTO_DIR}/wlr-screencopy-unstable-v1-client-protocol.h"
    COMMAND "${WAYLAND_SCANNER}" private-code  "${SCREENCOPY_XML}" "${PROTO_DIR}/wlr-screencopy-unstable-v1-protocol.c"
    DEPENDS "${SCREENCOPY_XML}"
)

add_library(hyprlithic_protocols STATIC
    "${PROTO_DIR}/xdg-shell-protocol.c"
    "${PROTO_DIR}/wlr-layer-shell-unstable-v1-protocol.c"
    "${PROTO_DIR}/wlr-screencopy-unstable-v1-protocol.c"
)
target_include_directories(hyprlithic_protocols PUBLIC "${PROTO_DIR}")
target_link_libraries(hyprlithic_protocols PUBLIC PkgConfig::WAYLAND_CLIENT)

add_library(hyprlithic_render STATIC
    src/egl_context.cpp
    src/liquid_glass.cpp
    src/wayland_layer.cpp
    src/bar_renderer.cpp
    src/c_api.cpp
)
target_include_directories(hyprlithic_render PUBLIC include PRIVATE src "${PROTO_DIR}")
target_compile_options(hyprlithic_render PRIVATE -Wall -Wextra -Wpedantic -Werror)
target_link_libraries(hyprlithic_render PUBLIC
    hyprlithic_protocols
    PkgConfig::WAYLAND_EGL
    PkgConfig::EGL
    PkgConfig::GLESV2
    PkgConfig::PANGOCAIRO
    PkgConfig::FONTCONFIG
)

if(ENABLE_ASAN)
    target_compile_options(hyprlithic_render PRIVATE -fsanitize=address,undefined -fno-omit-frame-pointer)
    target_link_options(hyprlithic_render PUBLIC -fsanitize=address,undefined)
endif()

enable_testing()
add_executable(render_unit_test tests/render_unit_test.cpp)
target_compile_options(render_unit_test PRIVATE -Wall -Wextra -Wpedantic -Werror)
target_link_libraries(render_unit_test PRIVATE hyprlithic_render)
add_test(NAME render_unit_test COMMAND render_unit_test "${CMAKE_CURRENT_SOURCE_DIR}/shaders")
