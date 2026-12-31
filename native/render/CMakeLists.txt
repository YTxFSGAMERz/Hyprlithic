cmake_minimum_required(VERSION 3.22)
project(hyprlithic_render LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(ENABLE_ASAN "Enable AddressSanitizer and UndefinedBehaviorSanitizer" OFF)

find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
pkg_check_modules(WAYLAND_CURSOR REQUIRED IMPORTED_TARGET wayland-cursor)
pkg_check_modules(WAYLAND_EGL    REQUIRED IMPORTED_TARGET wayland-egl)
pkg_check_modules(EGL            REQUIRED IMPORTED_TARGET egl)
pkg_check_modules(GLESV2         REQUIRED IMPORTED_TARGET glesv2)
pkg_check_modules(XKBCOMMON      REQUIRED IMPORTED_TARGET xkbcommon)
pkg_check_modules(PANGOCAIRO     REQUIRED IMPORTED_TARGET pangocairo)
pkg_check_modules(HARFBUZZ       REQUIRED IMPORTED_TARGET harfbuzz)
pkg_check_modules(CAIRO          REQUIRED IMPORTED_TARGET cairo)
pkg_check_modules(FONTCONFIG     REQUIRED IMPORTED_TARGET fontconfig)
pkg_check_modules(RSVG           REQUIRED IMPORTED_TARGET librsvg-2.0)

find_program(WAYLAND_SCANNER wayland-scanner REQUIRED)

set(PROTO_DIR "${CMAKE_CURRENT_BINARY_DIR}/protocols")
file(MAKE_DIRECTORY "${PROTO_DIR}")

set(LAYER_SHELL_XML "${CMAKE_CURRENT_SOURCE_DIR}/protocols/wlr-layer-shell-unstable-v1.xml")
set(SCREENCOPY_XML "${CMAKE_CURRENT_SOURCE_DIR}/protocols/wlr-screencopy-unstable-v1.xml")
set(XDG_SHELL_XML "/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml")
set(VIEWPORTER_XML "/usr/share/wayland-protocols/stable/viewporter/viewporter.xml")
set(FRAC_SCALE_XML "/usr/share/wayland-protocols/staging/fractional-scale/fractional-scale-v1.xml")
set(BG_EFFECT_XML "/usr/share/wayland-protocols/staging/ext-background-effect/ext-background-effect-v1.xml")
set(SESSION_LOCK_XML "/usr/share/wayland-protocols/staging/ext-session-lock/ext-session-lock-v1.xml")
set(CURSOR_SHAPE_XML "/usr/share/wayland-protocols/staging/cursor-shape/cursor-shape-v1.xml")
set(TABLET_V2_XML "/usr/share/wayland-protocols/stable/tablet/tablet-v2.xml")

function(add_wl_proto OUT_SRCS BASE_NAME XML_PATH)
    set(HDR "${PROTO_DIR}/${BASE_NAME}-client-protocol.h")
    set(SRC "${PROTO_DIR}/${BASE_NAME}-protocol.c")
    add_custom_command(
        OUTPUT "${HDR}" "${SRC}"
        COMMAND "${WAYLAND_SCANNER}" client-header "${XML_PATH}" "${HDR}"
        COMMAND "${WAYLAND_SCANNER}" private-code  "${XML_PATH}" "${SRC}"
        DEPENDS "${XML_PATH}"
    )
    list(APPEND ${OUT_SRCS} "${SRC}")
    set(${OUT_SRCS} "${${OUT_SRCS}}" PARENT_SCOPE)
endfunction()

set(PROTO_SRCS "")
add_wl_proto(PROTO_SRCS "xdg-shell" "${XDG_SHELL_XML}")
add_wl_proto(PROTO_SRCS "wlr-layer-shell-unstable-v1" "${LAYER_SHELL_XML}")
add_wl_proto(PROTO_SRCS "wlr-screencopy-unstable-v1" "${SCREENCOPY_XML}")
add_wl_proto(PROTO_SRCS "viewporter" "${VIEWPORTER_XML}")
add_wl_proto(PROTO_SRCS "fractional-scale-v1" "${FRAC_SCALE_XML}")
add_wl_proto(PROTO_SRCS "ext-background-effect-v1" "${BG_EFFECT_XML}")
add_wl_proto(PROTO_SRCS "ext-session-lock-v1" "${SESSION_LOCK_XML}")
add_wl_proto(PROTO_SRCS "tablet-v2" "${TABLET_V2_XML}")
add_wl_proto(PROTO_SRCS "cursor-shape-v1" "${CURSOR_SHAPE_XML}")

add_library(hyprlithic_protocols STATIC ${PROTO_SRCS})
target_include_directories(hyprlithic_protocols PUBLIC "${PROTO_DIR}")
target_link_libraries(hyprlithic_protocols PUBLIC PkgConfig::WAYLAND_CLIENT)

add_library(hyprlithic_render STATIC
    src/egl_context.cpp
    src/m3_shapes.cpp
    src/text_engine.cpp
    src/texture_store.cpp
    src/shader_library.cpp
    src/scene_renderer.cpp
    src/liquid_glass.cpp
    src/wayland_context.cpp
    src/wayland_layer.cpp
    src/bar_renderer.cpp
    src/c_api.cpp
)
target_include_directories(hyprlithic_render PUBLIC include PRIVATE src "${PROTO_DIR}")
target_compile_options(hyprlithic_render PRIVATE -Wall -Wextra -Wpedantic -Werror -Wconversion -Wshadow)
target_link_libraries(hyprlithic_render PUBLIC
    hyprlithic_protocols
    PkgConfig::WAYLAND_CLIENT
    PkgConfig::WAYLAND_CURSOR
    PkgConfig::WAYLAND_EGL
    PkgConfig::EGL
    PkgConfig::GLESV2
    PkgConfig::XKBCOMMON
    PkgConfig::PANGOCAIRO
    PkgConfig::HARFBUZZ
    PkgConfig::CAIRO
    PkgConfig::FONTCONFIG
    PkgConfig::RSVG
)

if(ENABLE_ASAN)
    target_compile_options(hyprlithic_render PRIVATE -fsanitize=address,undefined -fno-omit-frame-pointer)
    target_link_options(hyprlithic_render PUBLIC -fsanitize=address,undefined)
endif()

enable_testing()
add_executable(render_unit_test tests/render_unit_test.cpp)
target_compile_options(render_unit_test PRIVATE -Wall -Wextra -Wpedantic -Werror -Wconversion -Wshadow)
target_link_libraries(render_unit_test PRIVATE hyprlithic_render)
add_test(NAME render_unit_test COMMAND render_unit_test "${CMAKE_CURRENT_SOURCE_DIR}/shaders")
