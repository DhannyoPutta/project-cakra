#include "viewer.h"

#include <WebView2.h>
#include <sddl.h>
#include <shlobj.h>
#include <userenv.h>

#include <atomic>
#include <cstdio>
#include <filesystem>
#include <map>
#include <memory>
#include <mutex>
#include <sstream>
#include <thread>

namespace {

constexpr wchar_t kName[] = L"cakrawala.page.";
constexpr UINT kPlace = WM_APP, kHeard = WM_APP + 1, kShow = WM_APP + 2, kFocus = WM_APP + 3;
// No page that a step makes is larger, and a wrong number should not take all memory.
constexpr uint64_t kMost = 1ull << 30;
// For the browser with all its programs. A page that wants more ends, and not the computer.
constexpr uint64_t kMemory = 4ull << 30;

struct Place {
  RECT frame{}, page{};  // Both from the corner of the window. `frame` is the part of the page that shows.
  int zoom = 1000;
};

struct Heard {
  Say what;
  uint64_t number = 0;
  uint32_t where = 0;
};

HWND frame_ = nullptr, page_ = nullptr, flutter_ = nullptr;
bool is_shown = true, is_loaded = false, was_there = false;
Place place_;
HANDLE to_inside = nullptr;
DWORD main_ = 0;
DWORD inside_ = 0;
std::mutex speaking;

// Not to the window: if the app is gone, Windows took the window with it and said nothing.
void End() { PostThreadMessageW(main_, WM_QUIT, 0, 0); }

// One line for the app.
void Tell(const std::string& line) {
  std::lock_guard one(speaking);
  WriteAll(GetStdHandle(STD_OUTPUT_HANDLE), (line + "\n").data(), line.size() + 1);
}

void AskInside(Ask what, uint32_t number = 0) {
  char bytes[5] = {(char)what};
  memcpy(bytes + 1, &number, 4);
  WriteAll(to_inside, bytes, what == Ask::Zoom ? 5 : 1);
}

struct Finding {
  DWORD app;
  HWND window = nullptr, flutter = nullptr;
};

// The window of the app is the one that Flutter draws in.
Finding FindWindowOf(DWORD app) {
  Finding found{app};
  EnumWindows([](HWND window, LPARAM to) {
    auto* found = reinterpret_cast<Finding*>(to);
    DWORD owner = 0;
    GetWindowThreadProcessId(window, &owner);
    if (owner != found->app) return TRUE;
    found->flutter = FindWindowExW(window, nullptr, L"FLUTTERVIEW", nullptr);
    if (found->flutter) found->window = window;
    return found->flutter ? FALSE : TRUE;
  }, reinterpret_cast<LPARAM>(&found));
  return found;
}

void PutPage() {
  const RECT& f = place_.frame;
  const RECT& p = place_.page;
  const bool is_there = is_shown && is_loaded && f.right > f.left && f.bottom > f.top;
  SetWindowPos(frame_, HWND_TOP, f.left, f.top, f.right - f.left, f.bottom - f.top, SWP_NOACTIVATE | (is_there ? SWP_SHOWWINDOW : SWP_HIDEWINDOW));
  if (is_there != was_there) AskInside(is_there ? Ask::Show : Ask::Hide);
  was_there = is_there;
  // Without waiting for it, because it could never answer.
  if (page_) SetWindowPos(page_, nullptr, p.left - f.left, p.top - f.top, p.right - p.left, p.bottom - p.top, SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
}

// The window of the browser itself, inside of that of the page.
HWND BrowserWindow() {
  const HWND outer = page_ ? FindWindowExW(page_, nullptr, L"Chrome_WidgetWin_0", nullptr) : nullptr;
  return outer ? FindWindowExW(outer, nullptr, L"Chrome_WidgetWin_1", nullptr) : nullptr;
}

bool PageHasKeyboard() {
  const HWND has = GetFocus();
  return has && (has == frame_ || IsChild(frame_, has));
}

// Windows shares the keyboard between windows inside of each other by itself, but not across the walls of a
// box. Without this, a click into the page would not bring the keyboard there.
void Join() {
  static DWORD joined = 0;
  const HWND browser = BrowserWindow();
  const DWORD its = browser ? GetWindowThreadProcessId(browser, nullptr) : 0;
  if (its && its != joined && AttachThreadInput(GetCurrentThreadId(), its, TRUE)) joined = its;
}

// The browser hands the keyboard only as far as its outer window. From here it goes on, but only if the page has it already.
void HandOn() {
  Join();
  const HWND browser = BrowserWindow();
  if (browser && PageHasKeyboard() && GetFocus() != browser) SetFocus(browser);
}

// Takes the keyboard from the page, if it has it. It never takes it from another program.
void BackToApp() {
  if (flutter_ && PageHasKeyboard()) SetFocus(flutter_);
}

void Hear(const Heard& heard) {
  switch (heard.what) {
    case Say::Window: {
      const HWND window = reinterpret_cast<HWND>((uintptr_t)heard.number);
      DWORD owner = 0;
      GetWindowThreadProcessId(window, &owner);
      if (page_ || owner != inside_) return;
      page_ = window;
      SetWindowLongPtrW(page_, GWL_STYLE, WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
      if (!SetParent(page_, frame_)) return Tell("problem window " + std::to_string(GetLastError()));
      ShowWindowAsync(page_, SW_SHOWNA);
      return PutPage();
    }
    case Say::Loaded:
      is_loaded = true;
      PutPage();
      Join();
      return Tell("shown");
    // The app answers with where the keyboard goes.
    case Say::Forward: return Tell("leave forward");
    case Say::Back: return Tell("leave back");
    case Say::Escape: return Tell("leave escape");
    case Say::Moved: return HandOn();
    case Say::Focus: HandOn(); return Tell("focus");
    case Say::Lost: return Tell("lost");
    case Say::Problem: {
      char words[64];
      sprintf_s(words, "problem browser %u %08x", heard.where, (uint32_t)heard.number);
      return Tell(words);
    }
    default: return;
  }
}

LRESULT CALLBACK OfFrame(HWND window, UINT message, WPARAM one, LPARAM two) {
  switch (message) {
    case kPlace: {
      std::unique_ptr<Place> place(reinterpret_cast<Place*>(two));
      if (place->zoom != place_.zoom) AskInside(Ask::Zoom, (uint32_t)place->zoom);
      place_ = *place;
      PutPage();
      return 0;
    }
    case kShow:
      is_shown = one != 0;
      if (!is_shown) BackToApp();
      PutPage();
      return 0;
    case kFocus:
      if (one == 'a') BackToApp();
      else if (was_there) AskInside(one == 'b' ? Ask::Back : Ask::Forward);
      return 0;
    case kHeard: {
      std::unique_ptr<Heard> heard(reinterpret_cast<Heard*>(two));
      Hear(*heard);
      return 0;
    }
    // Also when the window of the app closes.
    case WM_DESTROY: PostQuitMessage(0); return 0;
  }
  return DefWindowProcW(window, message, one, two);
}

// Nobody of less rights can send messages to the frame, so what is in them comes from here.
void ListenToApp(HWND frame) {
  HANDLE from = GetStdHandle(STD_INPUT_HANDLE);
  std::string line;
  char letter;
  while (ReadAll(from, &letter, 1)) {
    if (letter != '\n') {
      if (line.size() < 4000000) line += letter;
      continue;
    }
    std::istringstream words(line);
    std::string what, more;
    words >> what;
    if (what == "place") {
      auto place = std::make_unique<Place>();
      RECT &f = place->frame, &p = place->page;
      if (words >> f.left >> f.top >> f.right >> f.bottom >> p.left >> p.top >> p.right >> p.bottom >> place->zoom && PostMessageW(frame, kPlace, 0, reinterpret_cast<LPARAM>(place.get()))) place.release();
    } else if (what == "show" && words >> more) {
      PostMessageW(frame, kShow, more == "yes", 0);
    } else if (what == "focus" && words >> more) {
      PostMessageW(frame, kFocus, more == "app" ? 'a' : more == "back" ? 'b' : 'f', 0);
    }
#ifdef VIEWER_TRY
    // A click as Windows would bring it, but not with the mouse of the user.
    else if (what == "press") {
      const HWND browser = BrowserWindow(), drawn = FindWindowExW(browser, nullptr, L"Chrome_RenderWidgetHostHWND", nullptr);
      const HWND to = drawn ? drawn : browser;
      PostMessageW(to, WM_MOUSEMOVE, 0, MAKELPARAM(300, 60));
      PostMessageW(to, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(300, 60));
      PostMessageW(to, WM_LBUTTONUP, 0, MAKELPARAM(300, 60));
    } else if (what == "who") {
      GUITHREADINFO now{sizeof now};
      GetGUIThreadInfo(GetWindowThreadProcessId(frame, nullptr), &now);
      char name[64] = "";
      GetClassNameA(now.hwndFocus, name, 64);
      Tell("keyboard " + std::string(name));
    } else if (what == "tool") {
      const std::string rest = line.substr(5);
      const uint32_t length = (uint32_t)rest.size();
      std::string bytes(1, (char)Ask::Tool);
      bytes.append(reinterpret_cast<const char*>(&length), 4).append(rest);
      WriteAll(to_inside, bytes.data(), bytes.size());
    }
#endif
    line.clear();
  }
  End();
}

void ListenToInside(HANDLE from, HWND frame) {
  char letter;
  while (ReadAll(from, &letter, 1)) {
    auto heard = std::make_unique<Heard>();
    heard->what = (Say)letter;
    if (letter == (char)Say::Window && !ReadAll(from, &heard->number, 8)) break;
    if (letter == (char)Say::Problem) {
      uint8_t where = 0;
      uint32_t code = 0;
      if (!ReadAll(from, &where, 1) || !ReadAll(from, &code, 4)) break;
      heard->where = where, heard->number = code;
    }
#ifdef VIEWER_TRY
    if (letter == (char)Say::Answer) {
      uint32_t length = 0;
      if (!ReadAll(from, &length, 4)) break;
      std::string text(length, 0);
      if (!ReadAll(from, text.data(), length)) break;
      Tell("answer " + text);
      continue;
    }
#endif
    // Somebody who talks too much is not heard any more.
    if (PostMessageW(frame, kHeard, 0, reinterpret_cast<LPARAM>(heard.get()))) heard.release();
  }
  Tell("ended");
  End();
}

// Only what the browser needs. The environment of the user can hold passwords and more.
std::vector<wchar_t> Surroundings(const std::wstring& folder) {
  std::vector<wchar_t> all;
  auto add = [&](const std::wstring& one) { all.insert(all.end(), one.begin(), one.end()), all.push_back(0); };
  // In the order of the alphabet, as Windows wants it.
  add(L"LOCALAPPDATA=" + folder);
  for (const wchar_t* name : {L"NUMBER_OF_PROCESSORS", L"OS", L"PROCESSOR_ARCHITECTURE", L"ProgramData", L"ProgramFiles", L"ProgramFiles(x86)", L"SystemDrive", L"SystemRoot"}) {
    wchar_t value[1024];
    const DWORD length = GetEnvironmentVariableW(name, value, 1024);
    if (length && length < 1024) add(std::wstring(name) + L"=" + value);
  }
  add(L"TEMP=" + folder + L"\\Temp");
  add(L"TMP=" + folder + L"\\Temp");
  wchar_t windows[MAX_PATH];
  GetWindowsDirectoryW(windows, MAX_PATH);
  add(L"windir=" + std::wstring(windows));
  all.push_back(0);
  return all;
}

#ifdef VIEWER_TRY
// Tells which programs in the box crashed, also those that Windows keeps quiet about. `crashed TYPE CODE` for each.
void WatchCrashes(HANDLE port) {
  using Query = LONG(WINAPI*)(HANDLE, int, void*, ULONG, ULONG*);
  const auto query = reinterpret_cast<Query>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "NtQueryInformationProcess"));
  struct One { HANDLE process; std::string type; };
  std::map<DWORD, One> all;
  DWORD what = 0;
  ULONG_PTR key = 0;
  OVERLAPPED* about = nullptr;
  while (GetQueuedCompletionStatus(port, &what, &key, &about, INFINITE)) {
    const DWORD number = (DWORD) reinterpret_cast<uintptr_t>(about);
    if (what == JOB_OBJECT_MSG_NEW_PROCESS) {
      const HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, number);
      if (!process) { Tell("unwatched " + std::to_string(number)); continue; }
      // 60 is the command line, as a UNICODE_STRING with its text behind it.
      std::vector<char> room(1 << 16);
      std::string type = "main";
      if (query && query(process, 60, room.data(), (ULONG)room.size() - 2, nullptr) >= 0) {
        const std::wstring line = *reinterpret_cast<wchar_t**>(room.data() + 8);
        const size_t at = line.find(L"--type=");
        if (at != std::wstring::npos) {
          type.clear();
          for (size_t i = at + 7; i < line.size() && line[i] != L' ' && line[i] != L'"'; i++) type += (char)line[i];
        }
      }
      all[number] = {process, type};
    } else if ((what == JOB_OBJECT_MSG_EXIT_PROCESS || what == JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS) && all.count(number)) {
      DWORD code = 0;
      GetExitCodeProcess(all[number].process, &code);
      CloseHandle(all[number].process);
      // All codes of a crash begin with 8 or C. An end that somebody asked for has a small number.
      char words[96];
      sprintf_s(words, "crashed %.60s %08lx", all[number].type.c_str(), code);
      if (code >= 0x80000000 && code < 0xF0000000) Tell(words);
      all.erase(number);
    }
  }
}
#endif

struct Started {
  HANDLE process = nullptr, job = nullptr;
  std::string problem;
};

// Starts the other half in its box. `gives` and `takes` are its ends of the pipes, and all that it gets from here.
Started StartInside(PSID box, const std::wstring& folder, const std::wstring& given, HANDLE gives, HANDLE takes, const Walls& walls) {
  Started started;
  auto fails = [&](const char* where) {
    started.problem = std::string("problem ") + where + " " + std::to_string(GetLastError());
    return started;
  };
  started.job = CreateJobObjectW(nullptr, nullptr);
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
  limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
  limits.JobMemoryLimit = kMemory;
  if (!started.job || !SetInformationJobObject(started.job, JobObjectExtendedLimitInformation, &limits, sizeof limits)) return fails("job");
#ifdef VIEWER_TRY
  JOBOBJECT_ASSOCIATE_COMPLETION_PORT to{nullptr, CreateIoCompletionPort(INVALID_HANDLE_VALUE, nullptr, 0, 1)};
  if (!to.CompletionPort || !SetInformationJobObject(started.job, JobObjectAssociateCompletionPortInformation, &to, sizeof to)) return fails("watch");
  std::thread(WatchCrashes, to.CompletionPort).detach();
#endif

  SIZE_T size = 0;
  InitializeProcThreadAttributeList(nullptr, 4, 0, &size);
  std::vector<char> room(size);
  auto* list = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(room.data());
  SECURITY_CAPABILITIES rights{box, nullptr, 0, 0};
  // Without these two WebView2 does not start. Neither is about the network or files.
  std::vector<SID_AND_ATTRIBUTES> few;
  for (const wchar_t* one : {L"lpacCom", L"registryRead"}) {
    PSID *groups = nullptr, *sids = nullptr;
    DWORD many = 0, count = 0;
    if (!DeriveCapabilitySidsFromName(one, &groups, &many, &sids, &count) || !count) return fails("rights");
    few.push_back({sids[0], SE_GROUP_ENABLED});
  }
  rights.Capabilities = few.data(), rights.CapabilityCount = (DWORD)few.size();
  HANDLE handed[] = {gives, takes};
  // The strict kind of box: also what every app from the store may read is closed.
  DWORD strict = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
  if (!InitializeProcThreadAttributeList(list, 4, 0, &size) ||
      !UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handed, sizeof handed, nullptr, nullptr) ||
      !UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST, &started.job, sizeof started.job, nullptr, nullptr) ||
      (walls.box && (!UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &rights, sizeof rights, nullptr, nullptr) ||
                     !UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY, &strict, sizeof strict, nullptr, nullptr))))
    return fails("rights");
  STARTUPINFOEXW start{};
  start.StartupInfo = {.cb = sizeof start, .dwFlags = STARTF_USESTDHANDLES, .hStdInput = gives, .hStdOutput = takes};
  start.lpAttributeList = list;
  wchar_t self[MAX_PATH];
  GetModuleFileNameW(nullptr, self, MAX_PATH);
  std::wstring line = L"\"" + std::wstring(self) + L"\" inside \"" + folder + L"\"" + (given.empty() ? L"" : L" " + given);
#ifdef VIEWER_TRY
  // The other program of the tests, with what the test wants it to know after the walls.
  if (given.find(L"probe") != std::wstring::npos) {
    wcscpy_s(wcsrchr(self, L'\\') + 1, 10, L"probe.exe");
    wchar_t more[1024] = L"";
    GetEnvironmentVariableW(L"PROBE", more, 1024);
    line = L"\"" + std::wstring(self) + L"\" inside . " + given + L" " + more;
  }
#endif
  auto around = Surroundings(folder);
  PROCESS_INFORMATION made{};
  const BOOL worked = CreateProcessW(self, line.data(), nullptr, nullptr, TRUE, EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT, around.data(), folder.c_str(), &start.StartupInfo, &made);
  if (!worked) return fails("start");
  DeleteProcThreadAttributeList(list);
  CloseHandle(made.hThread);
  started.process = made.hProcess;
  inside_ = made.dwProcessId;
  return started;
}

// Ends everything in the job, and waits until it is gone, because its folder can go only then.
void EndAll(HANDLE job) {
  TerminateJobObject(job, 0);
  for (int i = 0; i < 200; i++) {
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION now{};
    if (!QueryInformationJobObject(job, JobObjectBasicAccountingInformation, &now, sizeof now, nullptr) || !now.ActiveProcesses) return;
    Sleep(10);
  }
}

std::filesystem::path Packages() {
  LPWSTR path = nullptr;
  std::filesystem::path all;
  if (SUCCEEDED(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &path))) all = std::filesystem::path(path) / L"Packages";
  CoTaskMemFree(path);
  return all;
}

// Windows forgets the name of a box also if some of its files could not go yet. So the folder counts.
void Delete(const std::wstring& name) {
  const auto folder = Packages() / name;
  std::error_code problem;
  for (int i = 0; i < 60; i++) {
    DeleteAppContainerProfile(name.c_str());
    if (!std::filesystem::exists(folder, problem)) return;
    std::filesystem::remove_all(folder, problem);
    Sleep(50);
  }
}

}  // namespace

int Outside(DWORD app, const Walls& walls, const std::wstring& given) {
  HANDLE from_app = GetStdHandle(STD_INPUT_HANDLE);
  uint64_t length = 0;
  if (!ReadAll(from_app, &length, 8) || length > kMost) return 2;
  std::vector<char> page(length);
  if (!ReadAll(from_app, page.data(), length)) return 2;

  LPWSTR version = nullptr;
  const HRESULT has = GetAvailableCoreWebView2BrowserVersionString(nullptr, &version);
  if (FAILED(has) || !version) return Tell("problem missing"), 1;
  CoTaskMemFree(version);

  Finding found = FindWindowOf(app);
  WNDCLASSW kind{};
  kind.lpfnWndProc = OfFrame, kind.hInstance = GetModuleHandleW(nullptr), kind.lpszClassName = L"CakrawalaPageFrame", kind.hCursor = LoadCursorW(nullptr, IDC_ARROW);
  RegisterClassW(&kind);
#ifdef VIEWER_TRY
  // A window far away from the screen, for tests without the app.
  if (!app) {
    WNDCLASSW other{};
    other.lpfnWndProc = DefWindowProcW, other.hInstance = kind.hInstance, other.lpszClassName = L"CakrawalaTry";
    RegisterClassW(&other);
    found.window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, other.lpszClassName, L"try", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, -20000, 40, 1116, 739, nullptr, nullptr, kind.hInstance, nullptr);
    ShowWindow(found.window, SW_SHOWNOACTIVATE);
  }
#endif
  if (!found.window) return Tell("problem window 0"), 1;
  flutter_ = found.flutter;
#ifdef VIEWER_TRY
  if (!app) flutter_ = found.window;
#endif
  frame_ = CreateWindowExW(WS_EX_NOPARENTNOTIFY, kind.lpszClassName, L"", WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 0, 0, found.window, nullptr, kind.hInstance, nullptr);
  if (!frame_) return Tell("problem frame " + std::to_string(GetLastError())), 1;

  // A new box for each page: no page finds anything of another one.
  GUID one;
  if (FAILED(CoCreateGuid(&one))) return 1;
  wchar_t name[64];
  swprintf_s(name, L"%s%08lx%04x%04x%02x%02x%02x%02x%02x%02x%02x%02x", kName, one.Data1, one.Data2, one.Data3, one.Data4[0], one.Data4[1], one.Data4[2], one.Data4[3], one.Data4[4], one.Data4[5], one.Data4[6], one.Data4[7]);
  // Says to `ClearOld` that this one is in use.
  HANDLE used = CreateMutexW(nullptr, FALSE, (std::wstring(L"Local\\") + name).c_str());
  PSID box = nullptr;
  const HRESULT made = CreateAppContainerProfile(name, L"Cakrawala page", L"Shows one page without any rights", nullptr, 0, &box);
  if (FAILED(made)) return Tell("problem box " + std::to_string((uint32_t)made)), 1;
  LPWSTR text = nullptr, path = nullptr;
  ConvertSidToStringSidW(box, &text);
  std::wstring folder;
  if (SUCCEEDED(GetAppContainerFolderPath(text, &path))) folder = path;
  CoTaskMemFree(path);
  LocalFree(text);

  SECURITY_ATTRIBUTES handed{sizeof handed, nullptr, TRUE};
  HANDLE its_in = nullptr, its_out = nullptr, from_inside = nullptr;
  Started started;
  if (folder.empty() || !CreatePipe(&its_in, &to_inside, &handed, 1 << 16) || !CreatePipe(&from_inside, &its_out, &handed, 1 << 16)) {
    started.problem = "problem folder 0";
  } else {
    SetHandleInformation(to_inside, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(from_inside, HANDLE_FLAG_INHERIT, 0);
    started = StartInside(box, folder, given, its_in, its_out, walls);
    CloseHandle(its_in);
    CloseHandle(its_out);
  }
  if (started.problem.empty()) {
    main_ = GetCurrentThreadId();
    const HWND frame = frame_;
    std::thread([page = std::move(page), length] {
      WriteAll(to_inside, &length, 8);
      WriteAll(to_inside, page.data(), page.size());
      // Only now, so that nothing gets between the bytes of the page.
      ListenToApp(frame_);
    }).detach();
    std::thread(ListenToInside, from_inside, frame).detach();
    MSG message;
    while (GetMessageW(&message, nullptr, 0, 0) > 0) {
      TranslateMessage(&message);
      DispatchMessageW(&message);
    }
  } else {
    Tell(started.problem);
  }
  if (started.job) EndAll(started.job);
  Delete(name);
  FreeSid(box);
  if (used) CloseHandle(used);
  // The threads wait for pipes that may never end.
  ExitProcess(started.problem.empty() ? 0 : 1);
}

int ClearOld() {
  std::vector<std::wstring> old;
  std::error_code problem;
  for (const auto& one : std::filesystem::directory_iterator(Packages(), problem)) {
    if (one.path().filename().native().starts_with(kName)) old.push_back(one.path().filename());
  }
  for (const auto& name : old) {
    HANDLE used = OpenMutexW(SYNCHRONIZE, FALSE, (L"Local\\" + name).c_str());
    if (used) CloseHandle(used);
    else Delete(name);
  }
  return 0;
}
