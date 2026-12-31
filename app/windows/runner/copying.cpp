#include "copying.h"

#include <shlwapi.h>
#include <wincodec.h>
#include <wrl/client.h>

#include <cstring>

using Microsoft::WRL::ComPtr;

namespace {

// The PNG is one that Flutter wrote, so nothing of a stranger is read here.
HRESULT PointsOf(const std::vector<uint8_t>& png, UINT* width, UINT* height, std::vector<uint8_t>* points) {
  ComPtr<IWICImagingFactory> factory;
  ComPtr<IWICBitmapDecoder> decoder;
  ComPtr<IWICBitmapFrameDecode> frame;
  ComPtr<IWICBitmapSource> plain;
  ComPtr<IStream> stream;
  stream.Attach(SHCreateMemStream(png.data(), static_cast<UINT>(png.size())));
  if (stream == nullptr) return E_OUTOFMEMORY;
  HRESULT how = CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&factory));
  if (FAILED(how) || FAILED(how = factory->CreateDecoderFromStream(stream.Get(), nullptr, WICDecodeMetadataCacheOnDemand, &decoder)) ||
      FAILED(how = decoder->GetFrame(0, &frame)) || FAILED(how = WICConvertBitmapSource(GUID_WICPixelFormat32bppPBGRA, frame.Get(), &plain)) ||
      FAILED(how = plain->GetSize(width, height))) {
    return how;
  }
  points->resize(size_t{*width} * *height * 4);
  return plain->CopyPixels(nullptr, *width * 4, static_cast<UINT>(points->size()), points->data());
}

// A bitmap as the clipboard wants it, from the last row to the first. It has no transparency, because the
// programs that need this one show something else in its place. White is what they have below it.
std::vector<uint8_t> BitmapOf(UINT width, UINT height, const std::vector<uint8_t>& points) {
  const size_t row = (size_t{width} * 3 + 3) & ~size_t{3};
  std::vector<uint8_t> bitmap(sizeof(BITMAPINFOHEADER) + row * height);
  BITMAPINFOHEADER head = {sizeof(head)};
  head.biWidth = static_cast<LONG>(width);
  head.biHeight = static_cast<LONG>(height);
  head.biPlanes = 1;
  head.biBitCount = 24;
  head.biCompression = BI_RGB;
  head.biSizeImage = static_cast<DWORD>(row * height);
  std::memcpy(bitmap.data(), &head, sizeof(head));
  for (UINT y = 0; y < height; y++) {
    const uint8_t* from = points.data() + size_t{width} * 4 * y;
    uint8_t* to = bitmap.data() + sizeof(head) + row * (height - 1 - y);
    for (UINT x = 0; x < width; x++, from += 4) {
      // The colours are multiplied with it already.
      const int missing = 255 - from[3];
      for (int part = 0; part < 3; part++) *to++ = static_cast<uint8_t>(from[part] + missing);
    }
  }
  return bitmap;
}

bool Put(UINT format, const std::vector<uint8_t>& bytes) {
  HGLOBAL place = GlobalAlloc(GMEM_MOVEABLE, bytes.size());
  if (place == nullptr) return false;
  std::memcpy(GlobalLock(place), bytes.data(), bytes.size());
  GlobalUnlock(place);
  // From then on, it belongs to Windows.
  if (SetClipboardData(format, place) != nullptr) return true;
  const DWORD why = GetLastError();
  GlobalFree(place);
  SetLastError(why);
  return false;
}

}  // namespace

DWORD CopyPicture(HWND window, const std::vector<uint8_t>& png, const std::vector<uint8_t>& drawing) {
  UINT width = 0, height = 0;
  std::vector<uint8_t> points;
  const HRESULT read = PointsOf(png, &width, &height, &points);
  if (FAILED(read)) return static_cast<DWORD>(read);
  const std::vector<uint8_t> bitmap = BitmapOf(width, height, points);
  // Another program can have it open for a moment.
  bool is_open = false;
  for (int go = 0; go < 10 && !(is_open = OpenClipboard(window) != FALSE); go++) Sleep(10);
  if (!is_open) return GetLastError();
  // The best one comes first, because some programs take the first that they know.
  const bool is_there = EmptyClipboard() != FALSE && (drawing.empty() || Put(RegisterClipboardFormatW(L"image/svg+xml"), drawing)) &&
                        Put(RegisterClipboardFormatW(L"PNG"), png) && Put(CF_DIB, bitmap);
  const DWORD why = is_there ? 0 : GetLastError();
  CloseClipboard();
  return why;
}
