#include "viewer.h"

#include <WebView2.h>
#include <WebView2EnvironmentOptions.h>
#include <flutter/encodable_value.h>
#include <flutter/standard_method_codec.h>
#include <shlwapi.h>
#include <wrl.h>

#include <filesystem>
#include <string>
#include <thread>

using flutter::EncodableMap;
using flutter::EncodableValue;
using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;

namespace {

// Only this address is answered, by us. `.invalid` never belongs to anybody, and `http` gives a page
// fewer rights than `https`.
constexpr wchar_t kPage[] = L"http://page.invalid/";

// What the page may do, said to the page itself. `sandbox` takes its origin, forms and windows away.
constexpr wchar_t kRules[] =
    L"Content-Security-Policy: sandbox allow-scripts; default-src 'none'; "
    L"script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; "
    L"font-src data:; media-src data: blob:; worker-src blob:; connect-src data: blob:; "
    L"form-action 'none'; base-uri 'none'; webrtc 'block'\r\n"
    L"Referrer-Policy: no-referrer\r\nX-DNS-Prefetch-Control: off\r\n";

// The browser finds no address at all, not even that of this computer, and sends everything to a proxy
// that it cannot find either.
constexpr wchar_t kSwitches[] =
    L"--host-resolver-rules=\"MAP * ~NOTFOUND\" --proxy-server=\"socks5://nowhere.invalid:1\" "
    L"--proxy-bypass-list=\"<-loopback>\" --webrtc-ip-handling-policy=disable_non_proxied_udp "
    L"--dns-prefetch-disable --no-pings --disable-background-networking --disable-component-update "
    L"--disable-domain-reliability";

// Runs before the page and in each frame. No rule for pages stops these calls to other computers.
constexpr wchar_t kFirst[] =
    L"for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', "
    L"'WebTransport']) Object.defineProperty(window, name, { value: undefined });";

std::wstring Wide(const std::string& text) {
  std::wstring wide(MultiByteToWideChar(CP_UTF8, 0, text.data(), (int)text.size(), nullptr, 0), 0);
  MultiByteToWideChar(CP_UTF8, 0, text.data(), (int)text.size(), wide.data(), (int)wide.size());
  return wide;
}

std::string Narrow(const wchar_t* text) {
  if (!text) return "";
  std::string narrow(WideCharToMultiByte(CP_UTF8, 0, text, -1, nullptr, 0, nullptr, nullptr), 0);
  WideCharToMultiByte(CP_UTF8, 0, text, -1, narrow.data(), (int)narrow.size(), nullptr, nullptr);
  narrow.pop_back();
  return narrow;
}

struct Text {
  LPWSTR is = nullptr;
  ~Text() { CoTaskMemFree(is); }
};

std::wstring Set(const wchar_t* name) {
  wchar_t value[1024];
  const DWORD length = GetEnvironmentVariableW(name, value, 1024);
  return length && length < 1024 ? std::wstring(value, length) : L"";
}

}  // namespace

struct Viewer::Inside : std::enable_shared_from_this<Viewer::Inside> {
  HWND window;
  // Lies above the picture of Flutter, and holds the page.
  HWND frame = nullptr;
  flutter::MethodChannel<>* channel = nullptr;
  ComPtr<ICoreWebView2Environment> environment;
  ComPtr<ICoreWebView2Controller> controller;
  ComPtr<ICoreWebView2> view;
  std::string page;
  RECT place{};
  std::filesystem::path folder;
  // For the test only: which of the walls stand. All of them if nothing is said.
  std::wstring walls = Set(L"VIEWER_WALLS");
  bool Has(const wchar_t* wall) { return walls.empty() || walls.find(wall) != std::wstring::npos; }

  void Say(const std::string& what, const std::string& more) {
    if (channel) channel->InvokeMethod("said", std::make_unique<EncodableValue>(what + " " + more));
  }

  void Put(const RECT& there) {
    place = there;
    const int wide = there.right - there.left, tall = there.bottom - there.top;
    if (!frame) {
      frame = CreateWindowExW(0, L"STATIC", L"", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | SS_NOTIFY, there.left,
                              there.top, wide, tall, window, nullptr, GetModuleHandleW(nullptr), nullptr);
    }
    SetWindowPos(frame, HWND_TOP, there.left, there.top, wide, tall, SWP_NOACTIVATE);
    if (controller) controller->put_Bounds({0, 0, wide, tall});
  }

  bool Failed(HRESULT result, const char* what) {
    if (SUCCEEDED(result)) return false;
    char code[16];
    sprintf_s(code, "%08lx", (unsigned long)result);
    Say("problem", std::string(what) + " " + code);
    return true;
  }

  void Open() {
    wchar_t temp[MAX_PATH];
    GetTempPathW(MAX_PATH, temp);
    GUID one;
    if (FAILED(CoCreateGuid(&one))) return;
    wchar_t name[40];
    StringFromGUID2(one, name, 40);
    folder = std::filesystem::path(temp) / (std::wstring(L"closed-viewer-") + name);
    auto options = Make<CoreWebView2EnvironmentOptions>();
    options->put_AdditionalBrowserArguments(((Has(L"switches") ? std::wstring(kSwitches) : L"") + L" " + Set(L"VIEWER_MORE")).c_str());
    options->put_IsCustomCrashReportingEnabled(TRUE);
    options->put_AreBrowserExtensionsEnabled(FALSE);
    auto me = shared_from_this();
    Failed(CreateCoreWebView2EnvironmentWithOptions(
               nullptr, folder.c_str(), options.Get(),
               Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
                   [me](HRESULT result, ICoreWebView2Environment* made) -> HRESULT {
                     // Closed again in the meantime.
                     if (me->folder.empty() || me->Failed(result, "environment")) return S_OK;
                     me->environment = made;
                     me->Control();
                     return S_OK;
                   }).Get()),
           "start");
  }

  void Control() {
    auto me = shared_from_this();
    auto done = Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
        [me](HRESULT result, ICoreWebView2Controller* made) -> HRESULT {
          if (made && me->folder.empty()) return made->Close();
          if (me->Failed(result, "controller")) return S_OK;
          me->controller = made;
          made->get_CoreWebView2(&me->view);
          me->Put(me->place);
          ComPtr<ICoreWebView2Controller4> four;
          if (SUCCEEDED(me->controller.As(&four))) four->put_AllowExternalDrop(FALSE);
          me->CloseDoors();
          if (!me->Has(L"script")) return me->view->Navigate(kPage);
          return me->view->AddScriptToExecuteOnDocumentCreated(
              kFirst, Callback<ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler>([me](HRESULT added, LPCWSTR) -> HRESULT {
                        if (!me->Failed(added, "script") && me->view) me->view->Navigate(kPage);
                        return S_OK;
                      }).Get());
        });
    ComPtr<ICoreWebView2Environment10> ten;
    ComPtr<ICoreWebView2ControllerOptions> options;
    if (SUCCEEDED(environment.As(&ten)) && SUCCEEDED(ten->CreateCoreWebView2ControllerOptions(&options))) {
      options->put_IsInPrivateModeEnabled(Has(L"private"));
      Failed(ten->CreateCoreWebView2ControllerWithOptions(frame, options.Get(), done.Get()), "options");
    } else {
      Say("problem", "this WebView2 is too old");
    }
  }

  // An older WebView2 may lack one of these. Then nothing is shown.
  void CloseDoors() {
    ComPtr<ICoreWebView2Settings> settings;
    view->get_Settings(&settings);
    settings->put_IsWebMessageEnabled(FALSE);
    settings->put_AreHostObjectsAllowed(FALSE);
    settings->put_AreDevToolsEnabled(FALSE);
    settings->put_AreDefaultContextMenusEnabled(FALSE);
    settings->put_AreDefaultScriptDialogsEnabled(FALSE);
    settings->put_IsStatusBarEnabled(FALSE);
    settings->put_IsBuiltInErrorPageEnabled(FALSE);
    settings->put_IsZoomControlEnabled(FALSE);
    ComPtr<ICoreWebView2Settings8> more;
    if (Failed(settings.As(&more), "settings")) return;
    more->put_AreBrowserAcceleratorKeysEnabled(FALSE);
    more->put_IsGeneralAutofillEnabled(FALSE);
    more->put_IsPasswordAutosaveEnabled(FALSE);
    // It would ask Microsoft about addresses.
    more->put_IsReputationCheckingRequired(FALSE);

    auto me = shared_from_this();
    EventRegistrationToken token;
    // Asks us about each request. Without the wall `requests`, only our page is answered.
    ComPtr<ICoreWebView2_22> newer;
    if (Failed(view.As(&newer), "requests")) return;
    newer->AddWebResourceRequestedFilterWithRequestSourceKinds(
        L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL);
    view->add_WebResourceRequested(
        Callback<ICoreWebView2WebResourceRequestedEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2WebResourceRequestedEventArgs* asked) -> HRESULT {
              ComPtr<ICoreWebView2WebResourceRequest> request;
              asked->get_Request(&request);
              Text address;
              request->get_Uri(&address.is);
              ComPtr<ICoreWebView2WebResourceResponse> answer;
              if (wcscmp(address.is, kPage) == 0) {
                ComPtr<IStream> bytes;
                bytes.Attach(SHCreateMemStream((const BYTE*)me->page.data(), (UINT)me->page.size()));
                const std::wstring head = std::wstring(L"Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n") +
                                          (me->Has(L"rules") ? kRules : L"");
                me->environment->CreateWebResourceResponse(bytes.Get(), 200, L"OK", head.c_str(), &answer);
              } else if (me->Has(L"requests")) {
                me->Say("refused", Narrow(address.is));
                me->environment->CreateWebResourceResponse(nullptr, 403, L"Closed", L"", &answer);
              }
              if (answer) asked->put_Response(answer.Get());
              return S_OK;
            }).Get(),
        &token);
    auto leave = Callback<ICoreWebView2NavigationStartingEventHandler>(
        [me](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* asked) -> HRESULT {
          Text address;
          asked->get_Uri(&address.is);
          if (wcscmp(address.is, kPage) != 0 && me->Has(L"requests")) {
            me->Say("stayed", Narrow(address.is).substr(0, 80));
            asked->put_Cancel(TRUE);
          }
          return S_OK;
        });
    view->add_NavigationStarting(leave.Get(), &token);
    view->add_FrameNavigationStarting(leave.Get(), &token);
    // These doors stay shut in the test with open walls too, because they reach the screen, the files or
    // other programs of the user.
    view->add_NewWindowRequested(
        Callback<ICoreWebView2NewWindowRequestedEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs* asked) -> HRESULT {
              Text address;
              asked->get_Uri(&address.is);
              me->Say("no window", Narrow(address.is));
              return asked->put_Handled(TRUE);
            }).Get(),
        &token);
    view->add_PermissionRequested(
        Callback<ICoreWebView2PermissionRequestedEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2PermissionRequestedEventArgs* asked) -> HRESULT {
              COREWEBVIEW2_PERMISSION_KIND kind;
              asked->get_PermissionKind(&kind);
              me->Say("no permission", std::to_string((int)kind));
              return asked->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);
            }).Get(),
        &token);
    newer->add_DownloadStarting(
        Callback<ICoreWebView2DownloadStartingEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2DownloadStartingEventArgs* asked) -> HRESULT {
              me->Say("no download", "");
              asked->put_Handled(TRUE);
              return asked->put_Cancel(TRUE);
            }).Get(),
        &token);
    newer->add_LaunchingExternalUriScheme(
        Callback<ICoreWebView2LaunchingExternalUriSchemeEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2LaunchingExternalUriSchemeEventArgs* asked) -> HRESULT {
              me->Say("no other program", "");
              return asked->put_Cancel(TRUE);
            }).Get(),
        &token);
    view->add_NavigationCompleted(
        Callback<ICoreWebView2NavigationCompletedEventHandler>(
            [me](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs* asked) -> HRESULT {
              BOOL worked = FALSE;
              asked->get_IsSuccess(&worked);
              me->Say("loaded", worked ? "yes" : "no");
              return S_OK;
            }).Get(),
        &token);
  }

  // For the test only: input and questions that do not pass through the mouse of the user.
  void Tool(const std::string& method, const std::string& words, std::shared_ptr<flutter::MethodResult<>> result) {
    if (Set(L"VIEWER_TEST").empty() || !view) return result->Error("closed");
    view->CallDevToolsProtocolMethod(
        Wide(method).c_str(), Wide(words).c_str(),
        Callback<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>([result](HRESULT code, LPCWSTR said) -> HRESULT {
          if (FAILED(code)) result->Error("tool", Narrow(said));
          else result->Success(EncodableValue(Narrow(said)));
          return S_OK;
        }).Get());
  }

  // The browser needs a moment to end, and only then its folder can go.
  std::thread Close() {
    HANDLE browser = nullptr;
    if (view) {
      UINT32 id = 0;
      view->get_BrowserProcessId(&id);
      browser = OpenProcess(SYNCHRONIZE | PROCESS_TERMINATE, FALSE, id);
    }
    if (controller) controller->Close();
    view.Reset();
    controller.Reset();
    environment.Reset();
    if (frame) DestroyWindow(std::exchange(frame, nullptr));
    return std::thread([browser, old = std::exchange(folder, {})] {
      if (browser) {
        if (WaitForSingleObject(browser, 3000) == WAIT_TIMEOUT) TerminateProcess(browser, 1);
        CloseHandle(browser);
      }
      std::error_code problem;
      for (int i = 0; i < 40 && !old.empty() && std::filesystem::exists(old, problem); i++) {
        std::filesystem::remove_all(old, problem);
        Sleep(50);
      }
    });
  }
};

Viewer::Viewer(flutter::FlutterEngine* engine, HWND window) : inside_(std::make_shared<Inside>()) {
  inside_->window = window;
  channel_ = std::make_unique<flutter::MethodChannel<>>(engine->messenger(), "cakrawala/viewer",
                                                        &flutter::StandardMethodCodec::GetInstance());
  inside_->channel = channel_.get();
  channel_->SetMethodCallHandler([me = inside_](const auto& call, std::unique_ptr<flutter::MethodResult<>> result) {
    const auto* words = std::get_if<EncodableMap>(call.arguments());
    auto number = [&](const char* name) { return (LONG)std::get<int32_t>(words->at(EncodableValue(name))); };
    if (call.method_name() == "show" || call.method_name() == "move") {
      me->Put({number("left"), number("top"), number("right"), number("bottom")});
      if (call.method_name() == "show") {
        me->page = std::get<std::string>(words->at(EncodableValue("page")));
        if (me->view) me->view->Navigate(kPage);
        else if (!me->environment) me->Open();
      }
    } else if (call.method_name() == "hide") {
      me->Close().detach();
    } else if (call.method_name() == "tool") {
      return me->Tool(std::get<std::string>(words->at(EncodableValue("method"))),
                      std::get<std::string>(words->at(EncodableValue("words"))), std::move(result));
    } else {
      return result->NotImplemented();
    }
    result->Success();
  });
}

Viewer::~Viewer() {
  inside_->channel = nullptr;
  inside_->Close().join();
}

void Viewer::WindowMoved() {
  if (inside_->controller) inside_->controller->NotifyParentWindowPositionChanged();
}
