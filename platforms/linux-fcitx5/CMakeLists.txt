cmake_minimum_required(VERSION 3.20)
project(bangla-fcitx5 VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(Fcitx5Core REQUIRED)

set(BANGLA_FFI_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../core/bangla-ffi" CACHE PATH "Path to bangla-ffi")
set(BANGLA_FFI_LIB "${CMAKE_CURRENT_SOURCE_DIR}/../../target/release/libbangla_ffi.a" CACHE FILEPATH "Path to libbangla_ffi.a")

add_library(bangla MODULE
    src/bangla_fcitx5.cpp
)

target_include_directories(bangla PRIVATE
    "${BANGLA_FFI_ROOT}/include"
)

target_link_libraries(bangla PRIVATE
    Fcitx5::Core
    "${BANGLA_FFI_LIB}"
    pthread
    dl
    m
)

set_target_properties(bangla PROPERTIES PREFIX "")

configure_file(data/bangla-addon.conf.in "${CMAKE_CURRENT_BINARY_DIR}/bangla-addon.conf" @ONLY)

install(TARGETS bangla DESTINATION "${FCITX_INSTALL_ADDONDIR}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/bangla-addon.conf" DESTINATION "${FCITX_INSTALL_PKGDATADIR}/addon" RENAME bangla.conf)
install(FILES data/bangla.conf DESTINATION "${FCITX_INSTALL_PKGDATADIR}/inputmethod")
