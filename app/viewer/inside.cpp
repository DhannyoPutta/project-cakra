#include "viewer.h"

#include <WebView2.h>
#include <WebView2EnvironmentOptions.h>
#include <shlwapi.h>
#include <wrl.h>

#include <memory>
#include <mutex>
#include <thread>

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;

namespace {

// Only this address is answered, by us. `.invalid` never belongs to anybody, and `http` gives a page fewer rights than `https`.
constexpr wchar_t kPage[] = L"http://page.invalid/";

// The same as `OF_A_RESULT` in `crates/cli/src/board/door.rs`.
constexpr wchar_t kRules[] =
    L"Content-Security-Policy: sandbox; default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; "
    L"base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n";
// If scripts may run some day.
constexpr wchar_t kRulesWithScripts[] =
    L"Content-Security-Policy: sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; "
    L"img-src data: blob:; font-src data:; media-src data: blob:; worker-src blob:; connect-src data: blob:; "
    L"base-uri 'none'; form-action 'none'; frame-ancestors 'none'; webrtc 'block'\r\n";
constexpr wchar_t kHeaders[] =
    L"Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n"
    L"Referrer-Policy: no-referrer\r\nX-DNS-Prefetch-Control: off\r\n";

// Runs before the page, in each frame, if scripts may run. No rule for pages stops these calls to other computers.
constexpr wchar_t kFirst[] =
    L"for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', "
    L"'WebTransport']) Object.defineProperty(window, name, { value: undefined });";

// The browser finds no address and has no way to one. Microsoft can change what these do at any time, so
// nothing rests on them. The box is what holds.
constexpr wchar_t kSwitches[] =
    L"--host-resolver-rules=\"MAP * ~NOTFOUND\" --proxy-server=\"socks5://nowhere.invalid:1\" "
    L"--proxy-bypass-list=\"<-loopback>\" --webrtc-ip-handling-policy=disable_non_proxied_udp --disable-background-networking";

constexpr UINT kAsk = WM_APP, kEnd = WM_APP + 1;

HWND window_ = nullptr;
HANDLE from_ = nullptr, to_ = nullptr;
Walls walls_;
std::string page_;
std::mutex speaking;
ComPtr<ICoreWebView2Environment> environment_;
ComPtr<ICoreWebView2Controller> controller_;
ComPtr<ICoreWebView2> view_;
uint32_t zoom_ = 1000;
bool is_loaded = false;

struct Text {
  LPWSTR is = nullptr;
  ~Text() { CoTaskMemFree(is); }
};

void Tell(Say what, const void* more = nullptr, size_t size = 0) {
  std::lock_guard one(speaking);
  const char letter = (char)what;
  WriteAll(to_, &letter, 1);
  if (size) WriteAll(to_, more, size);
}

bool Failed(HRESULT result, uint8_t where) {
  if (SUCCEEDED(result)) return false;
  char bytes[5] = {(char)where};
  memcpy(bytes + 1, &result, 4);
  Tell(Say::Problem, bytes, 5);
  return true;
}

// The page itself, or a place in it.
bool IsHere(const wchar_t* address) {
  const size_t length = wcslen(kPage);
  return wcsncmp(address, kPage, length) == 0 && (address[length] == 0 || address[length] == L'#');
}

void Fit() {
  RECT now;
  GetClientRect(window_, &now);
  if (controller_) controller_->put_Bounds(now);
}

// Shuts every door that WebView2 has. If one of them cannot be shut, nothing is shown.
bool ShutDoors() {
  ComPtr<ICoreWebView2Settings> settings;
  ComPtr<ICoreWebView2Settings9> more;
  if (Failed(view_->get_Settings(&settings), 10) || Failed(settings.As(&more), 11)) return false;
  HRESULT all = S_OK;
  auto also = [&](HRESULT one) { if (FAILED(one)) all = one; };
  also(more->put_IsScriptEnabled(walls_.scripts));
  also(more->put_IsWebMessageEnabled(FALSE));
  also(more->put_AreHostObjectsAllowed(FALSE));
  also(more->put_AreDevToolsEnabled(FALSE));
  also(more->put_AreDefaultContextMenusEnabled(FALSE));
  also(more->put_AreDefaultScriptDialogsEnabled(FALSE));
  also(more->put_IsStatusBarEnabled(FALSE));
  also(more->put_IsBuiltInErrorPageEnabled(FALSE));
  also(more->put_AreBrowserAcceleratorKeysEnabled(FALSE));
  also(more->put_IsGeneralAutofillEnabled(FALSE));
  also(more->put_IsPasswordAutosaveEnabled(FALSE));
  also(more->put_IsSwipeNavigationEnabled(FALSE));
  // It would ask Microsoft about addresses.
  also(more->put_IsReputationCheckingRequired(FALSE));
  also(more->put_IsNonClientRegionSupportEnabled(FALSE));
  if (Failed(all, 12)) return false;

  ComPtr<ICoreWebView2_22> view;
  if (Failed(view_.As(&view), 13)) return false;
  EventRegistrationToken token;
  also(view->AddWebResourceRequestedFilterWithRequestSourceKinds(L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL));
  also(view->add_WebResourceRequested(
      Callback<ICoreWebView2WebResourceRequestedEventHandler>([](ICoreWebView2*, ICoreWebView2WebResourceRequestedEventArgs* asked) -> HRESULT {
        ComPtr<ICoreWebView2WebResourceRequest> request;
        Text address;
        ComPtr<ICoreWebView2WebResourceResponse> answer;
        if (SUCCEEDED(asked->get_Request(&request)) && SUCCEEDED(request->get_Uri(&address.is)) && IsHere(address.is)) {
          ComPtr<IStream> bytes;
          bytes.Attach(SHCreateMemStream(reinterpret_cast<const BYTE*>(page_.data()), (UINT)page_.size()));
          const std::wstring head = std::wstring(kHeaders) + (walls_.rules ? walls_.scripts ? kRulesWithScripts : kRules : L"");
          environment_->CreateWebResourceResponse(bytes.Get(), 200, L"OK", head.c_str(), &answer);
        } else if (walls_.requests) {
          environment_->CreateWebResourceResponse(nullptr, 403, L"Closed", L"", &answer);
        }
        return answer ? asked->put_Response(answer.Get()) : S_OK;
      }).Get(), &token));
  auto leave = Callback<ICoreWebView2NavigationStartingEventHandler>([](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* asked) -> HRESULT {
    Text address;
    if (FAILED(asked->get_Uri(&address.is)) || (walls_.requests && !IsHere(address.is))) return asked->put_Cancel(TRUE);
    return S_OK;
  });
  also(view->add_NavigationStarting(leave.Get(), &token));
  also(view->add_FrameNavigationStarting(leave.Get(), &token));
  also(view->add_NewWindowRequested(
      Callback<ICoreWebView2NewWindowRequestedEventHandler>([](ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs* asked) -> HRESULT { return asked->put_Handled(TRUE); }).Get(), &token));
  also(view->add_PermissionRequested(Callback<ICoreWebView2PermissionRequestedEventHandler>([](ICoreWebView2*, ICoreWebView2PermissionRequestedEventArgs* asked) -> HRESULT {
    return asked->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);
  }).Get(), &token));
  also(view->add_DownloadStarting(Callback<ICoreWebView2DownloadStartingEventHandler>([](ICoreWebView2*, ICoreWebView2DownloadStartingEventArgs* asked) -> HRESULT {
    asked->put_Handled(TRUE);
    return asked->put_Cancel(TRUE);
  }).Get(), &token));
  also(view->add_LaunchingExternalUriScheme(
      Callback<ICoreWebView2LaunchingExternalUriSchemeEventHandler>([](ICoreWebView2*, ICoreWebView2LaunchingExternalUriSchemeEventArgs* asked) -> HRESULT { return asked->put_Cancel(TRUE); }).Get(), &token));
  also(view->add_NavigationCompleted(Callback<ICoreWebView2NavigationCompletedEventHandler>([](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs* asked) -> HRESULT {
    BOOL worked = FALSE;
    asked->get_IsSuccess(&worked);
    if (worked && !is_loaded) is_loaded = true, Tell(Say::Loaded);
    return S_OK;
  }).Get(), &token));
  // The browser starts its lost parts again by itself. Without the main one, this program ends.
  also(view->add_ProcessFailed(Callback<ICoreWebView2ProcessFailedEventHandler>([](ICoreWebView2*, ICoreWebView2ProcessFailedEventArgs* what) -> HRESULT {
    COREWEBVIEW2_PROCESS_FAILED_KIND kind;
    if (SUCCEEDED(what->get_ProcessFailedKind(&kind)) && (kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED)) PostMessageW(window_, kEnd, 0, 0);
    return S_OK;
  }).Get(), &token));

  also(controller_->add_MoveFocusRequested(Callback<ICoreWebView2MoveFocusRequestedEventHandler>([](ICoreWebView2Controller*, ICoreWebView2MoveFocusRequestedEventArgs* asked) -> HRESULT {
    COREWEBVIEW2_MOVE_FOCUS_REASON reason;
    asked->get_Reason(&reason);
    Tell(reason == COREWEBVIEW2_MOVE_FOCUS_REASON_PREVIOUS ? Say::Back : Say::Forward);
    return asked->put_Handled(TRUE);
  }).Get(), &token));
  also(controller_->add_GotFocus(Callback<ICoreWebView2FocusChangedEventHandler>([](ICoreWebView2Controller*, IUnknown*) -> HRESULT { return Tell(Say::Focus), S_OK; }).Get(), &token));
  also(controller_->add_LostFocus(Callback<ICoreWebView2FocusChangedEventHandler>([](ICoreWebView2Controller*, IUnknown*) -> HRESULT { return Tell(Say::Lost), S_OK; }).Get(), &token));
  also(controller_->add_AcceleratorKeyPressed(Callback<ICoreWebView2AcceleratorKeyPressedEventHandler>([](ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs* key) -> HRESULT {
    COREWEBVIEW2_KEY_EVENT_KIND kind;
    UINT which = 0;
    key->get_KeyEventKind(&kind);
    key->get_VirtualKey(&which);
    if (which != VK_ESCAPE || kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN) return S_OK;
    Tell(Say::Escape);
    return key->put_Handled(TRUE);
  }).Get(), &token));
  ComPtr<ICoreWebView2Controller4> controller;
  if (Failed(controller_.As(&controller), 14)) return false;
  also(controller->put_AllowExternalDrop(FALSE));
  return !Failed(all, 15);
}

void Start(const std::wstring& folder) {
  auto options = Make<CoreWebView2EnvironmentOptions>();
  if (walls_.switches) options->put_AdditionalBrowserArguments(kSwitches);
  // What crashes stays here, and nobody is told.
  options->put_IsCustomCrashReportingEnabled(TRUE);
  options->put_AreBrowserExtensionsEnabled(FALSE);
#ifdef VIEWER_TRY
  options->put_AdditionalBrowserArguments(((walls_.switches ? std::wstring(kSwitches) : L"") + L" --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --log-net-log=\"" + folder + L"\\net.json\"").c_str());
#endif
  auto go = [] { Failed(view_->Navigate(kPage), 5); };
  auto controlled = Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>([go](HRESULT result, ICoreWebView2Controller* made) -> HRESULT {
    if (Failed(result, 3)) return S_OK;
    controller_ = made;
    controller_->get_CoreWebView2(&view_);
    if (!ShutDoors()) return S_OK;
    controller_->put_ZoomFactor(zoom_ / 1000.0);
    Fit();
    if (!walls_.script) return go(), S_OK;
    return view_->AddScriptToExecuteOnDocumentCreated(kFirst, Callback<ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler>([go](HRESULT added, LPCWSTR) -> HRESULT {
      if (!Failed(added, 4)) go();
      return S_OK;
    }).Get());
  });
  Failed(CreateCoreWebView2EnvironmentWithOptions(nullptr, (folder + L"\\Browser").c_str(), options.Get(),
    Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>([controlled](HRESULT result, ICoreWebView2Environment* made) -> HRESULT {
      if (Failed(result, 1)) return S_OK;
      environment_ = made;
      ComPtr<ICoreWebView2Environment10> ten;
      ComPtr<ICoreWebView2ControllerOptions> how;
      if (Failed(environment_.As(&ten), 2) || Failed(ten->CreateCoreWebView2ControllerOptions(&how), 2)) return S_OK;
      how->put_IsInPrivateModeEnabled(TRUE);
      Failed(ten->CreateCoreWebView2ControllerWithOptions(window_, how.Get(), controlled.Get()), 3);
      return S_OK;
    }).Get()), 1);
}

#ifdef VIEWER_TRY
// Questions of a test, in the language of the tools of the browser: `METHOD {…}`.
void Tool(const std::string& said) {
  const size_t cut = said.find(' ');
  auto wide = [](const std::string& text) {
    std::wstring to(MultiByteToWideChar(CP_UTF8, 0, text.data(), (int)text.size(), nullptr, 0), 0);
    MultiByteToWideChar(CP_UTF8, 0, text.data(), (int)text.size(), to.data(), (int)to.size());
    return to;
  };
  auto answer = [](LPCWSTR text) {
    std::string narrow(WideCharToMultiByte(CP_UTF8, 0, text, -1, nullptr, 0, nullptr, nullptr), 0);
    WideCharToMultiByte(CP_UTF8, 0, text, -1, narrow.data(), (int)narrow.size(), nullptr, nullptr);
    if (!narrow.empty()) narrow.pop_back();
    const uint32_t length = (uint32_t)narrow.size();
    Tell(Say::Answer, (std::string(reinterpret_cast<const char*>(&length), 4) + narrow).data(), 4 + narrow.size());
  };
  if (!view_) return answer(L"no page yet");
  view_->CallDevToolsProtocolMethod(wide(said.substr(0, cut)).c_str(), wide(said.substr(cut + 1)).c_str(),
    Callback<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>([answer](HRESULT, LPCWSTR text) -> HRESULT { return answer(text ? text : L""), S_OK; }).Get());
}
#endif

LRESULT CALLBACK OfWindow(HWND window, UINT message, WPARAM one, LPARAM two) {
  switch (message) {
    case WM_SIZE: Fit(); return 0;
    case WM_MOVE: if (controller_) controller_->NotifyParentWindowPositionChanged(); return 0;
    case kAsk:
      if (one == (WPARAM)Ask::Zoom) {
        zoom_ = (uint32_t)two;
        if (controller_) controller_->put_ZoomFactor(zoom_ / 1000.0);
      } else if (!controller_) {
        return 0;
      } else if (one == (WPARAM)Ask::Show || one == (WPARAM)Ask::Hide) {
        // It looks only when this changes, and at the start the window was not there yet.
        controller_->put_IsVisible(FALSE);
        if (one == (WPARAM)Ask::Show) controller_->put_IsVisible(TRUE);
      } else {
        controller_->MoveFocus(one == (WPARAM)Ask::Back ? COREWEBVIEW2_MOVE_FOCUS_REASON_PREVIOUS : COREWEBVIEW2_MOVE_FOCUS_REASON_NEXT);
        Tell(Say::Moved);
      }
      return 0;
#ifdef VIEWER_TRY
    case kAsk + 100: {
      std::unique_ptr<std::string> said(reinterpret_cast<std::string*>(two));
      Tool(*said);
      return 0;
    }
#endif
    case kEnd: DestroyWindow(window); return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
  }
  return DefWindowProcW(window, message, one, two);
}

void Listen() {
  char letter;
  while (ReadAll(from_, &letter, 1)) {
    uint32_t number = 0;
    if ((letter == (char)Ask::Zoom || letter == (char)Ask::Tool) && !ReadAll(from_, &number, 4)) break;
#ifdef VIEWER_TRY
    if (letter == (char)Ask::Tool) {
      auto said = std::make_unique<std::string>(number, 0);
      if (!ReadAll(from_, said->data(), number)) break;
      PostMessageW(window_, kAsk + 100, 0, reinterpret_cast<LPARAM>(said.release()));
      continue;
    }
#endif
    PostMessageW(window_, kAsk, (WPARAM)letter, (LPARAM)number);
  }
  // The other half is gone, and with it perhaps the window.
  ExitProcess(0);
}

}  // namespace

int Inside(const std::wstring& folder, const Walls& walls) {
  walls_ = walls;
  // The crash reporter of the browser always fails in the strict box: it opens its pipe a second time, and the
  // browser lets only the system, the user and "all app packages" do that, which this box gives up. Nothing turns
  // the reporter off, and the page does not need it. Without this line, which the programs started from here
  // inherit, Windows shows the user an error window for each page.
  SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
  uint64_t length = 0;
  from_ = GetStdHandle(STD_INPUT_HANDLE), to_ = GetStdHandle(STD_OUTPUT_HANDLE);
  // Otherwise the browser gets them too, and what it prints would be taken for our words.
  for (const HANDLE one : {from_, to_}) SetHandleInformation(one, HANDLE_FLAG_INHERIT, 0);
  for (const DWORD one : {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE}) SetStdHandle(one, nullptr);
  if (!ReadAll(from_, &length, 8)) return 2;
  page_.resize(length);
  if (!ReadAll(from_, page_.data(), length)) return 2;
  if (Failed(OleInitialize(nullptr), 6)) return 1;

  WNDCLASSW kind{};
  kind.lpfnWndProc = OfWindow, kind.hInstance = GetModuleHandleW(nullptr), kind.lpszClassName = L"CakrawalaPage";
  RegisterClassW(&kind);
  window_ = CreateWindowExW(WS_EX_NOPARENTNOTIFY, kind.lpszClassName, L"", WS_POPUP | WS_CLIPCHILDREN, -20000, 0, 100, 100, nullptr, nullptr, kind.hInstance, nullptr);
  if (!window_) return Failed(HRESULT_FROM_WIN32(GetLastError()), 7), 1;
  const uint64_t number = reinterpret_cast<uintptr_t>(window_);
  Tell(Say::Window, &number, 8);
  std::thread(Listen).detach();
  Start(folder);
  MSG message;
  while (GetMessageW(&message, nullptr, 0, 0) > 0) {
    TranslateMessage(&message);
    DispatchMessageW(&message);
  }
  ExitProcess(0);
}
