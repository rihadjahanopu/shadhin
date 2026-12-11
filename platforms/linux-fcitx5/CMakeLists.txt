cmake_minimum_required(VERSION 3.20)

find_program(SHADHIN_PYTHON_EXECUTABLE NAMES python3 python REQUIRED)
execute_process(
    COMMAND "${SHADHIN_PYTHON_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/../../scripts/project_version.py"
    OUTPUT_VARIABLE SHADHIN_VERSION
    OUTPUT_STRIP_TRAILING_WHITESPACE
    RESULT_VARIABLE SHADHIN_VERSION_RESULT
)
if(NOT SHADHIN_VERSION_RESULT EQUAL 0 OR SHADHIN_VERSION STREQUAL "")
    message(FATAL_ERROR "Could not resolve Shadhin version from the Cargo workspace")
endif()

project(shadhin-fcitx5 VERSION "${SHADHIN_VERSION}" LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(Fcitx5Core REQUIRED)
find_package(Fcitx5Utils REQUIRED)

find_path(FCITX5_UTILS_INCLUDE_DIR
    NAMES
        fcitx-utils/eventloopinterface.h
        eventloopinterface.h
    HINTS
        /usr/include/Fcitx5/Utils
        /usr/include/Fcitx5
)

if(NOT FCITX5_UTILS_INCLUDE_DIR)
    message(FATAL_ERROR "Fcitx5Utils headers are required but eventloopinterface.h was not found")
endif()

set(BANGLA_FFI_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../core/bangla-ffi" CACHE PATH "Path to bangla-ffi")
set(BANGLA_FFI_LIB "${CMAKE_CURRENT_SOURCE_DIR}/../../target/release/libbangla_ffi.a" CACHE FILEPATH "Path to libbangla_ffi.a")

add_library(shadhin MODULE
    src/bangla_fcitx5.cpp
)

target_include_directories(shadhin PRIVATE
    "${BANGLA_FFI_ROOT}/include"
    "${FCITX5_UTILS_INCLUDE_DIR}"
)

target_link_libraries(shadhin PRIVATE
    Fcitx5::Core
    Fcitx5::Utils
    "${BANGLA_FFI_LIB}"
    pthread
    dl
    m
)

configure_file(data/shadhin-addon.conf.in "${CMAKE_CURRENT_BINARY_DIR}/shadhin-addon.conf" @ONLY)

install(TARGETS shadhin DESTINATION "${FCITX_INSTALL_ADDONDIR}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/shadhin-addon.conf" DESTINATION "${FCITX_INSTALL_PKGDATADIR}/addon" RENAME shadhin.conf)
install(FILES data/shadhin.conf DESTINATION "${FCITX_INSTALL_PKGDATADIR}/inputmethod")

enable_testing()
add_executable(fcitx5_addon_test
    tests/fcitx5_addon_test.cpp
)
target_include_directories(fcitx5_addon_test PRIVATE
    "${BANGLA_FFI_ROOT}/include"
)
target_link_libraries(fcitx5_addon_test PRIVATE
    "${BANGLA_FFI_LIB}"
    pthread
    dl
    m
)
add_test(NAME fcitx5_addon_test COMMAND fcitx5_addon_test)
