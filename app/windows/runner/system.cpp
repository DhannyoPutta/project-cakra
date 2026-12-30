#include "system.h"

#include <dwmapi.h>
#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <wincodec.h>
#include <wrl/client.h>

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include "text.h"

using flutter::EncodableList;
using flutter::EncodableValue;
using Microsoft::WRL::ComPtr;

namespace {

std::optional<std::wstring> Words(const EncodableList& with, size_t at) {
  const auto* text = std::get_if<std::string>(&with.at(at));
  return text == nullptr ? std::nullopt : std::make_optional(Wide(*text));
}

// `path` stays empty if the user cancels.
HRESULT Choose(HWND window, bool is_folder, const std::wstring& title, const std::optional<std::wstring>& start, std::wstring* path) {
  ComPtr<IFileDialog> dialog;
  HRESULT how = CoCreateInstance(is_folder ? CLSID_FileOpenDialog : CLSID_FileSaveDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dialog));
  if (FAILED(how)) return how;
  DWORD options = 0;
  dialog->GetOptions(&options);
  dialog->SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | (is_folder ? FOS_PICKFOLDERS : FOS_OVERWRITEPROMPT));
  dialog->SetTitle(title.c_str());
  std::wstring ending, pattern;
  if (is_folder && start) {
    ComPtr<IShellItem> folder;
    if (SUCCEEDED(SHCreateItemFromParsingName(start->c_str(), nullptr, IID_PPV_ARGS(&folder)))) dialog->SetFolder(folder.Get());
  } else if (start) {
    dialog->SetFileName(start->c_str());
    // Who types only a name gets a file of the same kind.
    ending = PathFindExtensionW(start->c_str());
    if (ending.size() > 1) {
      pattern = L"*" + ending;
      const COMDLG_FILTERSPEC kind = {pattern.c_str(), pattern.c_str()};
      dialog->SetFileTypes(1, &kind);
      dialog->SetDefaultExtension(ending.c_str() + 1);
    }
  }
  how = dialog->Show(window);
  if (how == HRESULT_FROM_WIN32(ERROR_CANCELLED)) return S_OK;
  if (FAILED(how)) return how;
  ComPtr<IShellItem> chosen;
  wchar_t* said = nullptr;
  how = dialog->GetResult(&chosen);
  if (SUCCEEDED(how)) how = chosen->GetDisplayName(SIGDN_FILESYSPATH, &said);
  if (FAILED(how)) return how;
  *path = said;
  CoTaskMemFree(said);
  return S_OK;
}

// Dart has checked it. Pages of files go there too, and not to what else opens such files.
bool Browse(const std::wstring& address) {
  wchar_t browser[256];
  DWORD length = ARRAYSIZE(browser);
  if (FAILED(AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_PROGID, L"https", nullptr, browser, &length))) return false;
  SHELLEXECUTEINFOW how = {sizeof(how)};
  how.fMask = SEE_MASK_CLASSNAME | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
  how.lpClass = browser;
  how.lpVerb = L"open";
  how.lpFile = address.c_str();
  how.nShow = SW_SHOWNORMAL;
  return ShellExecuteExW(&how) != FALSE;
}

std::vector<uint8_t> PngOf(HBITMAP picture) {
  ComPtr<IWICImagingFactory> factory;
  ComPtr<IWICBitmap> bitmap;
  ComPtr<IWICBitmapSource> plain;
  ComPtr<IStream> stream;
  ComPtr<IWICBitmapEncoder> encoder;
  ComPtr<IWICBitmapFrameEncode> frame;
  if (FAILED(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&factory))) ||
      // Most programs leave the part for transparency empty, and then nothing would show.
      FAILED(factory->CreateBitmapFromHBITMAP(picture, nullptr, WICBitmapIgnoreAlpha, &bitmap)) ||
      FAILED(WICConvertBitmapSource(GUID_WICPixelFormat24bppBGR, bitmap.Get(), &plain)) ||
      FAILED(CreateStreamOnHGlobal(nullptr, TRUE, &stream)) || FAILED(factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, &encoder)) ||
      FAILED(encoder->Initialize(stream.Get(), WICBitmapEncoderNoCache)) || FAILED(encoder->CreateNewFrame(&frame, nullptr)) ||
      FAILED(frame->Initialize(nullptr)) || FAILED(frame->WriteSource(plain.Get(), nullptr)) || FAILED(frame->Commit()) || FAILED(encoder->Commit())) {
    return {};
  }
  STATSTG about = {};
  stream->Stat(&about, STATFLAG_NONAME);
  stream->Seek({}, STREAM_SEEK_SET, nullptr);
  std::vector<uint8_t> bytes(static_cast<size_t>(about.cbSize.QuadPart));
  ULONG read = 0;
  stream->Read(bytes.data(), static_cast<ULONG>(bytes.size()), &read);
  bytes.resize(read);
  return bytes;
}

// Empty if there is no picture.
std::vector<uint8_t> Picture(HWND window) {
  // Another program can have it open for a moment.
  bool is_open = false;
  for (int go = 0; go < 10 && !(is_open = OpenClipboard(window) != FALSE); go++) Sleep(10);
  if (!is_open) return {};
  std::vector<uint8_t> bytes;
  if (HANDLE ready = GetClipboardData(RegisterClipboardFormatW(L"PNG"))) {
    if (const auto* from = static_cast<const uint8_t*>(GlobalLock(ready))) {
      bytes.assign(from, from + GlobalSize(ready));
      GlobalUnlock(ready);
    }
  } else if (HANDLE bitmap = GetClipboardData(CF_BITMAP)) {
    bytes = PngOf(static_cast<HBITMAP>(bitmap));
  }
  CloseClipboard();
  return bytes;
}

}  // namespace

System::System(HWND window, flutter::BinaryMessenger* messenger)
    : window_(window), channel_(messenger, "cakrawala/system", &flutter::StandardMethodCodec::GetInstance()) {
  channel_.SetMethodCallHandler([this](const flutter::MethodCall<EncodableValue>& call, std::unique_ptr<Result> result) {
    Answer(call.method_name(), std::get<EncodableList>(*call.arguments()), *result);
  });
}

void System::Paint(HDC on) const {
  RECT all;
  GetClientRect(window_, &all);
  SetDCBrushColor(on, page_);
  FillRect(on, &all, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
}

void System::Answer(const std::string& name, const EncodableList& with, Result& result) {
  if (name == "title") {
    SetWindowTextW(window_, Words(with, 0)->c_str());
    result.Success();
  } else if (name == "look") {
    const BOOL is_dark = std::get<bool>(with.at(0));
    const int64_t page = with.at(1).LongValue();
    page_ = RGB((page >> 16) & 255, (page >> 8) & 255, page & 255);
    // The number of `DWMWA_USE_IMMERSIVE_DARK_MODE`, which older tools do not know.
    DwmSetWindowAttribute(window_, 20, &is_dark, sizeof(is_dark));
    result.Success();
  } else if (name == "folder" || name == "file") {
    std::wstring path;
    const HRESULT how = Choose(window_, name == "folder", *Words(with, 0), Words(with, 1), &path);
    if (FAILED(how)) return result.Error("no_dialog", "Windows did not open the dialog (" + std::to_string(how) + ")");
    result.Success(path.empty() ? EncodableValue() : EncodableValue(Narrow(path)));
  } else if (name == "browser") {
    if (!Browse(*Words(with, 0))) return result.Error("no_browser", "No browser could be started");
    result.Success();
  } else if (name == "picture") {
    std::vector<uint8_t> bytes = Picture(window_);
    result.Success(bytes.empty() ? EncodableValue() : EncodableValue(std::move(bytes)));
  } else {
    result.NotImplemented();
  }
}
