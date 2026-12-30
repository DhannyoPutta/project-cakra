#!/usr/bin/env bash
# Makes the Windows folder of Flutter and puts the viewer into it. $1 is the folder with Microsoft's kit
# (package Microsoft.Web.WebView2, only its header and the small library that finds WebView2).
set -euo pipefail
cd "$(dirname "$0")"
rm -rf windows
flutter create --platforms=windows --project-name closed_viewer . > /dev/null
rm -rf test analysis_options.yaml README.md
mkdir -p third/include third/x64
cp "$1"/build/native/include/WebView2{,EnvironmentOptions}.h third/include/
cp "$1"/build/native/x64/WebView2LoaderStatic.lib third/x64/
cp "$1"/LICENSE.txt third/
W=windows/runner
sed -i 's/L"closed_viewer", origin/L"Closed viewer", origin/; s/origin(10, 10);/origin(::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? -20000 : 60, 40);/; s/size(1280, 720)/size(1116, 739)/' $W/main.cpp
sed -i 's/return ShowWindow(window_handle_, SW_SHOWNORMAL);/return ShowWindow(window_handle_, ::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? SW_SHOWNOACTIVATE : SW_SHOWNORMAL);/' $W/win32_window.cpp
sed -i 's/#include "win32_window.h"/#include "win32_window.h"\n#include "..\/..\/native\/viewer.h"/; s/^};$/  std::unique_ptr<Viewer> viewer_;\n};/' $W/flutter_window.h
sed -i 's/^  SetChildContent(\(.*\));$/  SetChildContent(\1);\n  viewer_ = std::make_unique<Viewer>(flutter_controller_->engine(), GetHandle());/; s/^  \/\/ Give Flutter, including plugins.*$/  if (message == WM_MOVE \&\& viewer_) viewer_->WindowMoved();\n&/; s/^void FlutterWindow::OnDestroy() {$/&\n  viewer_ = nullptr;/' $W/flutter_window.cpp
sed -i 's/^  "main.cpp"$/&\n  "..\/..\/native\/viewer.cpp"/; s/^target_link_libraries(\${BINARY_NAME} PRIVATE "dwmapi.lib")$/&\ntarget_link_libraries(${BINARY_NAME} PRIVATE "shlwapi.lib" "version.lib" "${CMAKE_SOURCE_DIR}\/..\/third\/x64\/WebView2LoaderStatic.lib")\ntarget_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}\/..\/third\/include")/' $W/CMakeLists.txt
grep -q APP_AWAY $W/main.cpp && grep -q APP_AWAY $W/win32_window.cpp && grep -q viewer_ $W/flutter_window.h && grep -q "make_unique<Viewer>" $W/flutter_window.cpp && grep -q "viewer.cpp" $W/CMakeLists.txt && grep -q LoaderStatic $W/CMakeLists.txt
