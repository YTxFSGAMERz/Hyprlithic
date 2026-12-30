cmake_minimum_required(VERSION 3.24)
project(hyprlithic_dock_render LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
pkg_check_modules(WAYLAND_EGL REQUIRED IMPORTED_TARGET wayland-egl)
pkg_check_modules(EGL REQUIRED IMPORTED_TARGET egl)
pkg_check_modules(GLESV2 REQUIRED IMPORTED_TARGET glesv2)

add_library(dock_render STATIC
    src/dock_renderer_core.cpp
)

target_include_directories(dock_render
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}/include
)

target_compile_options(dock_render
    PRIVATE
        -Wall
        -Wextra
        -Wpedantic
        -Werror
        -Wconversion
        -Wshadow
)

target_link_libraries(dock_render
    PUBLIC
        PkgConfig::WAYLAND_CLIENT
        PkgConfig::WAYLAND_EGL
        PkgConfig::EGL
        PkgConfig::GLESV2
)

option(DOCK_RENDER_BUILD_TESTS "Build standalone C++ unit tests" ON)
if(DOCK_RENDER_BUILD_TESTS)
    enable_testing()
    add_executable(dock_render_unit_test src/render_unit_test.cpp)
    target_compile_options(dock_render_unit_test PRIVATE -Wall -Wextra -Wpedantic -Werror)
    target_link_libraries(dock_render_unit_test PRIVATE dock_render)
    add_test(NAME dock_render_unit_test COMMAND dock_render_unit_test)
endif()
