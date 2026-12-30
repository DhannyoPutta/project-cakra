#!/usr/bin/env bash
# Makes the folders of the systems. With APP_AWAY, the window opens where nobody sees it and takes no focus.
set -euo pipefail
cd "$(dirname "$0")"
flutter create --platforms=windows,linux --project-name chart_trial . > /dev/null
rm -rf test analysis_options.yaml README.md
sed -i 's/origin(10, 10);/origin(::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? -20000 : 60, 40);/; s/size(1280, 720)/size(1456, 939)/' windows/runner/main.cpp
sed -i 's/return ShowWindow(window_handle_, SW_SHOWNORMAL);/return ShowWindow(window_handle_, ::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? SW_SHOWNOACTIVATE : SW_SHOWNORMAL);/' windows/runner/win32_window.cpp
sed -i 's/window, 1280, 720/window, 1440, 900/' linux/runner/my_application.cc
grep -q APP_AWAY windows/runner/main.cpp && grep -q APP_AWAY windows/runner/win32_window.cpp && grep -q 1440 linux/runner/my_application.cc
