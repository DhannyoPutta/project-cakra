// viewer show APP      shows a page in the window of the program with this number
// viewer clear         takes away what crashed viewers left
// viewer inside FOLDER only for itself

#include "viewer.h"

#include <shellapi.h>

int WINAPI wWinMain(HINSTANCE, HINSTANCE, PWSTR, int) {
  // What loads later also comes only from Windows itself. For the rest, `CMakeLists.txt` says it.
  SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
  int count = 0;
  wchar_t** words = CommandLineToArgvW(GetCommandLineW(), &count);
  const std::wstring what = count > 1 ? words[1] : L"", more = count > 2 ? words[2] : L"";
  Walls walls;
  std::wstring given;
#ifdef VIEWER_TRY
  // `rules,requests,script,switches,box,scripts` or some of them.
  if (count > 3) {
    given = words[3];
    auto has = [&](const wchar_t* one) { return (L"," + given + L",").find(L"," + std::wstring(one) + L",") != std::wstring::npos; };
    // The tests start this from node, which gives its children its own silence about crashes. The app does not.
    if (what == L"show") SetErrorMode(0);
    walls = {has(L"rules"), has(L"requests"), has(L"script"), has(L"switches"), has(L"box"), has(L"scripts")};
  }
#endif
  if (what == L"show" && count > 2) return Outside(_wtoi(more.c_str()), walls, given);
  if (what == L"clear") return ClearOld();
  if (what == L"inside" && count > 2) return Inside(more, walls);
  return 2;
}
