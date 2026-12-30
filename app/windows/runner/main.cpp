// The app on Windows. Everything in its window is drawn by Flutter.

#include <flutter/dart_project.h>
#include <objbase.h>
#include <shellapi.h>
#include <windows.h>

#include <string>
#include <vector>

#include "text.h"
#include "window.h"

int APIENTRY wWinMain(HINSTANCE, HINSTANCE, wchar_t*, int) {
  // `flutter run` reads what the app prints.
  AttachConsole(ATTACH_PARENT_PROCESS);
  // The dialogs of the system need it.
  if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE))) return EXIT_FAILURE;

  int count = 0;
  wchar_t** said = CommandLineToArgvW(GetCommandLineW(), &count);
  std::vector<std::string> words;
  for (int at = 1; at < count; at++) words.push_back(Narrow(said[at]));
  LocalFree(said);
  flutter::DartProject project(L"data");
  project.set_dart_entrypoint_arguments(std::move(words));

  {
    Window window;
    if (!window.Create(project)) return EXIT_FAILURE;
    MSG message;
    while (GetMessageW(&message, nullptr, 0, 0)) {
      TranslateMessage(&message);
      DispatchMessageW(&message);
    }
  }
  CoUninitialize();
  return EXIT_SUCCESS;
}
