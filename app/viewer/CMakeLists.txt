# The program that shows a page which a step made. It is its own project, so that it knows nothing of the app.
# The app adds it with `add_subdirectory` and puts `viewer.exe` next to itself.
cmake_minimum_required(VERSION 3.20)
project(viewer LANGUAGES CXX)

# Microsoft's kit: two headers and the small library that finds the WebView2 of Windows. BSD, three clauses.
set(KIT_VERSION 1.0.4443.33)
set(KIT_HASH a570cb0767db31c525040c4f889aa32cedbd71ff92d5fc2e0e98b85f9530d44b)
include(FetchContent)
FetchContent_Declare(webview2
  URL https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/${KIT_VERSION}/microsoft.web.webview2.${KIT_VERSION}.nupkg
  URL_HASH SHA256=${KIT_HASH} DOWNLOAD_NAME webview2.zip DOWNLOAD_EXTRACT_TIMESTAMP OFF)
FetchContent_GetProperties(webview2)
if(NOT webview2_POPULATED)
  FetchContent_MakeAvailable(webview2)
endif()
set(KIT ${webview2_SOURCE_DIR}/build/native)
# Its text has to come with the app.
set(VIEWER_LICENSE "${webview2_SOURCE_DIR}/LICENSE.txt" CACHE INTERNAL "")
if(CMAKE_GENERATOR_PLATFORM MATCHES "ARM64" OR CMAKE_SYSTEM_PROCESSOR MATCHES "ARM64")
  set(KIT_LIBRARY ${KIT}/arm64)
else()
  set(KIT_LIBRARY ${KIT}/x64)
endif()

function(add_viewer name)
  add_executable(${name} WIN32 main.cpp outside.cpp inside.cpp viewer.manifest)
  target_compile_features(${name} PRIVATE cxx_std_20)
  target_compile_definitions(${name} PRIVATE UNICODE _UNICODE NOMINMAX)
  target_compile_options(${name} PRIVATE /W4 /WX /utf-8 /guard:cf)
  # What it is linked with loads before its first line runs, so also that comes only from Windows itself.
  target_link_options(${name} PRIVATE /guard:cf /CETCOMPAT /DEPENDENTLOADFLAG:0x800)
  target_include_directories(${name} SYSTEM PRIVATE ${KIT}/include)
  target_link_libraries(${name} PRIVATE ${KIT_LIBRARY}/WebView2LoaderStatic.lib ole32 shell32 shlwapi userenv onecoreuap version advapi32 user32 gdi32)
  # Nothing to find beside the program: inside of its walls it could not read it.
  set_target_properties(${name} PROPERTIES MSVC_RUNTIME_LIBRARY "MultiThreaded")
endfunction()

add_viewer(viewer)
# With doors for the tests in it. It never comes with the app.
option(VIEWER_TRY "Also build the viewer for the tests" OFF)
if(VIEWER_TRY)
  add_viewer(viewer_try)
  target_compile_definitions(viewer_try PRIVATE VIEWER_TRY)
  add_executable(probe try/probe.cpp)
  target_compile_features(probe PRIVATE cxx_std_20)
  target_compile_definitions(probe PRIVATE UNICODE _UNICODE NOMINMAX)
  target_link_libraries(probe PRIVATE ws2_32 dnsapi winhttp shell32 user32 advapi32)
  set_target_properties(probe PROPERTIES MSVC_RUNTIME_LIBRARY "MultiThreaded")
endif()
