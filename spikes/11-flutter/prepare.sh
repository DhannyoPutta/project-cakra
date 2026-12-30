#!/usr/bin/env bash
# Makes the folders of the systems and sets the window: its name and size, and with APP_AWAY a place
# where nobody sees it and it takes no focus.
set -euo pipefail
cd "$(dirname "$0")"
# The terminal, with the repair of how it hears letters.
if [ ! -d third/xterm ]; then
  mkdir -p third/xterm
  curl -fsSL https://pub.dev/api/archives/xterm-4.0.0.tar.gz | tar -xz -C third/xterm
  patch -s -d third/xterm -p1 < xterm-letters.patch
fi
flutter create --platforms=windows,linux,web --project-name board_trial . > /dev/null
rm -rf test analysis_options.yaml
sed -i 's/L"board_trial", origin/L"Cakrawala", origin/; s/origin(10, 10);/origin(::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? -20000 : 60, 40);/; s/size(1280, 720)/size(1456, 939)/' windows/runner/main.cpp
sed -i 's/return ShowWindow(window_handle_, SW_SHOWNORMAL);/return ShowWindow(window_handle_, ::GetEnvironmentVariableW(L"APP_AWAY", nullptr, 0) ? SW_SHOWNOACTIVATE : SW_SHOWNORMAL);/' windows/runner/win32_window.cpp
sed -i 's/window, "board_trial"/window, "Cakrawala"/; s/window, 1280, 720/window, 1440, 900/' linux/runner/my_application.cc
grep -q APP_AWAY windows/runner/main.cpp && grep -q APP_AWAY windows/runner/win32_window.cpp && grep -q 1440 linux/runner/my_application.cc
