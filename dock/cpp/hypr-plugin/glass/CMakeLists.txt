cmake_minimum_required(VERSION 3.24)
project(hyprlithic_glass LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 26)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

# Embed dock/shaders/optics.glsl verbatim so GLSL math never drifts from the client renderer.
set(OPTICS_GLSL_PATH "${CMAKE_CURRENT_SOURCE_DIR}/../../../shaders/optics.glsl")
set(GENERATED_DIR "${CMAKE_CURRENT_BINARY_DIR}/generated")
file(MAKE_DIRECTORY "${GENERATED_DIR}")
file(READ "${OPTICS_GLSL_PATH}" OPTICS_GLSL_CONTENT)
file(WRITE "${GENERATED_DIR}/embedded_optics_glsl.hpp"
"#pragma once\n"
"#include <string_view>\n"
"namespace hyprlithic::glass {\n"
"inline constexpr std::string_view kEmbeddedOpticsGlsl = R\"HLOPTICS(\n"
"${OPTICS_GLSL_CONTENT}\n"
")HLOPTICS\";\n"
"} // namespace hyprlithic::glass\n"
)

add_library(hyprlithic_glass_core STATIC
    glass_optics_core.cpp
)

set_target_properties(hyprlithic_glass_core PROPERTIES
    CXX_VISIBILITY_PRESET hidden
)

target_include_directories(hyprlithic_glass_core
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}
        ${GENERATED_DIR}
)

target_compile_options(hyprlithic_glass_core
    PRIVATE
        -Wall
        -Wextra
        -Wpedantic
        -Werror
        -Wconversion
        -Wshadow
)

option(HYPRLITHIC_GLASS_BUILD_TESTS "Build standalone C++ unit tests" ON)
if(HYPRLITHIC_GLASS_BUILD_TESTS)
    enable_testing()
    add_executable(glass_unit_test glass_unit_test.cpp)
    target_compile_options(glass_unit_test
        PRIVATE
            -Wall
            -Wextra
            -Wpedantic
            -Werror
            -Wconversion
            -Wshadow
    )
    target_link_libraries(glass_unit_test PRIVATE hyprlithic_glass_core)
    add_test(NAME glass_unit_test COMMAND glass_unit_test)
endif()

option(HYPRLITHIC_GLASS_BUILD_PLUGIN "Build Hyprland 0.57.2 plugin shared library" ON)
if(HYPRLITHIC_GLASS_BUILD_PLUGIN)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(HYPRLAND REQUIRED hyprland)

    add_library(hyprlithic-glass SHARED
        hyprlithic_glass.cpp
    )

    set_target_properties(hyprlithic-glass PROPERTIES
        PREFIX ""
        OUTPUT_NAME "hyprlithic-glass"
        CXX_VISIBILITY_PRESET hidden
    )

    # Mark upstream Hyprland/system headers as SYSTEM so strict -Werror guards only our own code.
    target_include_directories(hyprlithic-glass
        PRIVATE
            ${CMAKE_CURRENT_SOURCE_DIR}
            ${GENERATED_DIR}
    )
    target_include_directories(hyprlithic-glass SYSTEM
        PRIVATE
            ${HYPRLAND_INCLUDE_DIRS}
    )

    target_compile_options(hyprlithic-glass
        PRIVATE
            ${HYPRLAND_CFLAGS_OTHER}
            -Wall
            -Wextra
            -Wpedantic
            -Werror
            -Wconversion
            -Wshadow
            -Wno-missing-field-initializers
    )

    target_link_libraries(hyprlithic-glass
        PRIVATE
            hyprlithic_glass_core
            GLESv2
            EGL
    )
endif()
