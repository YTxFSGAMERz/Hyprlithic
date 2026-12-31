cmake_minimum_required(VERSION 3.24)
project(hyprlithic_genie LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 26)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

add_library(hyprlithic_genie_core STATIC
    genie_math.cpp
)
set_target_properties(hyprlithic_genie_core PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(hyprlithic_genie_core
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}
)
target_compile_options(hyprlithic_genie_core
    PRIVATE
        -Wall
        -Wextra
        -Wpedantic
        -Werror
        -Wconversion
        -Wshadow
)

option(GENIE_BUILD_TESTS "Build standalone C++ unit tests for genie math" ON)
if(GENIE_BUILD_TESTS)
    enable_testing()
    add_executable(genie_unit_test genie_unit_test.cpp)
    target_compile_options(genie_unit_test
        PRIVATE
            -Wall
            -Wextra
            -Wpedantic
            -Werror
            -Wconversion
            -Wshadow
    )
    target_link_libraries(genie_unit_test PRIVATE hyprlithic_genie_core)
    add_test(NAME genie_unit_test COMMAND genie_unit_test)
endif()

option(GENIE_BUILD_PLUGIN "Build optional Hyprland 0.57.2 plugin .so" ON)
if(GENIE_BUILD_PLUGIN)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(HYPRLAND REQUIRED hyprland)
    pkg_check_modules(GLESV2 REQUIRED glesv2)
    pkg_check_modules(EGL REQUIRED egl)

    add_library(hyprlithic-genie SHARED
        hyprlithic_genie.cpp
    )
    set_target_properties(hyprlithic-genie PROPERTIES
        PREFIX ""
        OUTPUT_NAME "hyprlithic-genie"
        CXX_VISIBILITY_PRESET hidden
    )
    target_include_directories(hyprlithic-genie
        PRIVATE
            ${CMAKE_CURRENT_SOURCE_DIR}
    )
    target_include_directories(hyprlithic-genie
        SYSTEM PRIVATE
            ${HYPRLAND_INCLUDE_DIRS}
            ${GLESV2_INCLUDE_DIRS}
            ${EGL_INCLUDE_DIRS}
    )
    target_compile_options(hyprlithic-genie
        PRIVATE
            -Wall
            -Wextra
            -Wpedantic
            -Werror
            -Wshadow
    )
    target_link_libraries(hyprlithic-genie
        PRIVATE
            hyprlithic_genie_core
            ${GLESV2_LIBRARIES}
            ${EGL_LIBRARIES}
    )
endif()
