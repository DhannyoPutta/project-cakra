// Two halves of one program. `outside` runs with the rights of the user: it talks to the app, holds
// the place in its window, and clears up. `inside` runs in a box of Windows (an AppContainer) that has
// no right to the network or to the files of the user, and shows the page there.
//
// What `inside` says is not trusted. A page that breaks out of the browser would talk with its voice.
#pragma once

#include <windows.h>

#include <cstdint>
#include <string>
#include <vector>

// Whether pages may run scripts. In the page of the board they never could. The owner decides (D64).
constexpr bool kScripts = false;

// To `inside`, after the length of the page (8 bytes) and the page itself. One letter each.
enum class Ask : char { Forward = 'f', Back = 'b', Zoom = 'z', Show = 's', Hide = 'h', Tool = 't' };
// From `inside`. `Window` brings 8 bytes, `Problem` 5, and `Answer` (for tests) its length and text.
enum class Say : char { Window = 'W', Loaded = 'L', Forward = 'F', Back = 'B', Escape = 'E', Focus = 'G', Lost = 'O', Moved = 'M', Problem = 'P', Answer = 'A' };

// The walls beside the box. All of them stand, unless a test takes some away.
struct Walls {
  bool rules = true, requests = true, script = true, switches = true, box = true;
  bool scripts = kScripts;
};

int Outside(DWORD app, const Walls& walls, const std::wstring& given);
int Inside(const std::wstring& folder, const Walls& walls);
int ClearOld();

// All of it, or false.
inline bool ReadAll(HANDLE from, void* to, size_t size) {
  auto* at = static_cast<char*>(to);
  while (size) {
    DWORD got = 0;
    if (!ReadFile(from, at, (DWORD)(size < 1 << 20 ? size : 1 << 20), &got, nullptr) || !got) return false;
    at += got, size -= got;
  }
  return true;
}

inline bool WriteAll(HANDLE to, const void* from, size_t size) {
  auto* at = static_cast<const char*>(from);
  while (size) {
    DWORD put = 0;
    if (!WriteFile(to, at, (DWORD)(size < 1 << 20 ? size : 1 << 20), &put, nullptr) || !put) return false;
    at += put, size -= put;
  }
  return true;
}
