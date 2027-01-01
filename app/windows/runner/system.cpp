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
#include <utility>
#include <vector>

#include "copying.h"
#include "text.h"

using flutter::EncodableList;
using flutter::EncodableValue;
using Microsoft::WRL::ComPtr;

namespace {

std::optional<std::wstring> Words(const EncodableList& with, size_t at) {
  const auto* text = std::get_if<std::string>(&with.at(at));
  return text == nullptr ? std::nullopt : std::make_optional(Wide(*text));
}

// Each four numbers are one of them.
std::vector<Frame::Area> Areas(const EncodableValue& said) {
  std::vector<Frame::Area> all;
  const auto* numbers = std::get_if<EncodableList>(&said);
  const auto at = [numbers](size_t one) { return std::get<double>(numbers->at(one)); };
  for (size_t i = 0; numbers != nullptr && i + 3 < numbers->size(); i += 4) all.push_back({at(i), at(i + 1), at(i + 2), at(i + 3)});
  return all;
}

enum class What { kFolder, kFile, kData, kPictures };

// `paths` stays empty if the user cancels. `start` is where it begins, the name of the file or the
// endings of the pictures.
HRESULT Choose(HWND window, What what, const std::wstring& title, const std::optional<std::wstring>& start, EncodableList* paths) {
  ComPtr<IFileDialog> dialog;
  HRESULT how = CoCreateInstance(what == What::kFile ? CLSID_FileSaveDialog : CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dialog));
  if (FAILED(how)) return how;
  DWORD options = 0;
  dialog->GetOptions(&options);
  dialog->SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | (what == What::kFolder ? FOS_PICKFOLDERS : what == What::kFile ? FOS_OVERWRITEPROMPT : what == What::kData ? FOS_FILEMUSTEXIST : FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST));
  dialog->SetTitle(title.c_str());
  std::wstring ending, pattern;
  if (what == What::kFolder && start) {
    ComPtr<IShellItem> folder;
    if (SUCCEEDED(SHCreateItemFromParsingName(start->c_str(), nullptr, IID_PPV_ARGS(&folder)))) dialog->SetFolder(folder.Get());
  } else if (what == What::kPictures) {
    const COMDLG_FILTERSPEC kind = {L"Pictures", start->c_str()};
    dialog->SetFileTypes(1, &kind);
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
  const auto add = [paths](IShellItem* chosen) {
    wchar_t* said = nullptr;
    const HRESULT found = chosen->GetDisplayName(SIGDN_FILESYSPATH, &said);
    if (SUCCEEDED(found)) paths->push_back(EncodableValue(Narrow(said)));
    CoTaskMemFree(said);
    return found;
  };
  ComPtr<IShellItem> chosen;
  if (what != What::kPictures) return SUCCEEDED(how = dialog->GetResult(&chosen)) ? add(chosen.Get()) : how;
  ComPtr<IFileOpenDialog> open;
  ComPtr<IShellItemArray> all;
  DWORD count = 0;
  if (FAILED(how = dialog.As(&open)) || FAILED(how = open->GetResults(&all)) || FAILED(how = all->GetCount(&count))) return how;
  for (DWORD at = 0; at < count; at++) {
    if (FAILED(how = all->GetItemAt(at, chosen.ReleaseAndGetAddressOf())) || FAILED(how = add(chosen.Get()))) return how;
  }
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

System::System(HWND window, Frame* frame, flutter::BinaryMessenger* messenger)
    : window_(window), frame_(frame), channel_(messenger, "cakrawala/system", &flutter::StandardMethodCodec::GetInstance()) {
  channel_.SetMethodCallHandler([this](const flutter::MethodCall<EncodableValue>& call, std::unique_ptr<Result> result) {
    Answer(call.method_name(), std::get<EncodableList>(*call.arguments()), *result);
  });
  DragAcceptFiles(window_, TRUE);
}

void System::Drop(HDROP files) {
  POINT at;
  DragQueryPoint(files, &at);
  EncodableList paths;
  const UINT count = DragQueryFileW(files, 0xFFFFFFFF, nullptr, 0);
  for (UINT one = 0; one < count; one++) {
    std::wstring path(DragQueryFileW(files, one, nullptr, 0) + 1, L'\0');
    path.resize(DragQueryFileW(files, one, path.data(), static_cast<UINT>(path.size())));
    paths.push_back(EncodableValue(Narrow(path)));
  }
  DragFinish(files);
  const double scale = GetDpiForWindow(window_) / 96.0;
  channel_.InvokeMethod("dropped", std::make_unique<EncodableValue>(EncodableList{at.x / scale, at.y / scale, paths}));
}

void System::TellFull(bool is_full) {
  if (is_full == std::exchange(is_full_, is_full)) return;
  channel_.InvokeMethod("full", std::make_unique<EncodableValue>(EncodableList{is_full}));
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
  } else if (name == "frame") {
    const std::vector<Frame::Area> full = Areas(with.at(1));
    frame_->Set(Areas(with.at(0)), full.empty() ? std::nullopt : std::make_optional(full.front()));
    result.Success();
  } else if (name == "toggle" || name == "minimize") {
    PostMessageW(window_, WM_SYSCOMMAND, name == "minimize" ? SC_MINIMIZE : IsZoomed(window_) ? SC_RESTORE : SC_MAXIMIZE, 0);
    result.Success();
  } else if (name == "close") {
    PostMessageW(window_, WM_CLOSE, 0, 0);
    result.Success();
  } else if (name == "folder" || name == "file" || name == "data" || name == "pictures") {
    const What what = name == "folder" ? What::kFolder : name == "file" ? What::kFile : name == "data" ? What::kData : What::kPictures;
    std::optional<std::wstring> start;
    if (what == What::kFolder || what == What::kFile) {
      start = Words(with, 1);
    } else if (what == What::kPictures) {
      start = L"";
      for (const EncodableValue& ending : std::get<EncodableList>(with.at(1))) *start += L"*." + Wide(std::get<std::string>(ending)) + L";";
    }
    EncodableList paths;
    const HRESULT how = Choose(window_, what, *Words(with, 0), start, &paths);
    if (FAILED(how)) return result.Error("no_dialog", "Windows did not open the dialog (" + std::to_string(how) + ")");
    result.Success(paths.empty() ? EncodableValue() : what == What::kPictures ? EncodableValue(paths) : paths.front());
  } else if (name == "browser") {
    if (!Browse(*Words(with, 0))) return result.Error("no_browser", "No browser could be started");
    result.Success();
  } else if (name == "copy") {
    const DWORD why = CopyPicture(window_, std::get<std::vector<uint8_t>>(with.at(0)));
    if (why != 0) return result.Error("not_copied", "The clipboard did not take it (" + std::to_string(why) + ")");
    result.Success();
  } else if (name == "picture") {
    std::vector<uint8_t> bytes = Picture(window_);
    result.Success(bytes.empty() ? EncodableValue() : EncodableValue(std::move(bytes)));
  } else {
    result.NotImplemented();
  }
}
