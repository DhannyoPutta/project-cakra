// capture WINDOW FILE.BMP : a picture of one window as Windows puts it together, also off screen.
#include <windows.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <windows.graphics.capture.interop.h>
#include <windows.graphics.directx.direct3d11.interop.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>
#include <winrt/Windows.Graphics.DirectX.h>
#include <cstdio>
#include <vector>
using namespace winrt;
namespace Shot = winrt::Windows::Graphics::Capture;
namespace Draw = winrt::Windows::Graphics::DirectX;
int wmain(int, wchar_t** words) {
  init_apartment(apartment_type::multi_threaded);
  com_ptr<ID3D11Device> device; com_ptr<ID3D11DeviceContext> context;
  check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION, device.put(), nullptr, context.put()));
  com_ptr<::IInspectable> plain; check_hresult(CreateDirect3D11DeviceFromDXGIDevice(device.as<IDXGIDevice>().get(), plain.put()));
  auto graphics = plain.as<Draw::Direct3D11::IDirect3DDevice>();
  Shot::GraphicsCaptureItem item{nullptr};
  check_hresult(get_activation_factory<Shot::GraphicsCaptureItem, IGraphicsCaptureItemInterop>()->CreateForWindow((HWND)_wcstoui64(words[1], nullptr, 10), guid_of<Shot::GraphicsCaptureItem>(), put_abi(item)));
  auto pool = Shot::Direct3D11CaptureFramePool::CreateFreeThreaded(graphics, Draw::DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size());
  auto session = pool.CreateCaptureSession(item);
  session.StartCapture();
  Shot::Direct3D11CaptureFrame frame{nullptr};
  for (int i = 0; i < 60; i++) { Sleep(50); if (auto next = pool.TryGetNextFrame()) frame = next; }
  if (!frame) return puts("no picture came"), 1;
  auto access = frame.Surface().as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
  com_ptr<ID3D11Texture2D> from, copy; check_hresult(access->GetInterface(IID_PPV_ARGS(from.put())));
  D3D11_TEXTURE2D_DESC as; from->GetDesc(&as); as.Usage = D3D11_USAGE_STAGING; as.BindFlags = 0; as.CPUAccessFlags = D3D11_CPU_ACCESS_READ; as.MiscFlags = 0;
  check_hresult(device->CreateTexture2D(&as, nullptr, copy.put())); context->CopyResource(copy.get(), from.get());
  D3D11_MAPPED_SUBRESOURCE seen; check_hresult(context->Map(copy.get(), 0, D3D11_MAP_READ, 0, &seen));
  BITMAPINFOHEADER head{sizeof(head), (LONG)as.Width, -(LONG)as.Height, 1, 32}; BITMAPFILEHEADER file{0x4D42, (DWORD)(54 + as.Width * as.Height * 4), 0, 0, 54};
  FILE* out; _wfopen_s(&out, words[2], L"wb"); fwrite(&file, 14, 1, out); fwrite(&head, 40, 1, out);
  for (UINT y = 0; y < as.Height; y++) fwrite((char*)seen.pData + y * seen.RowPitch, 4, as.Width, out);
  fclose(out); printf("picture %ux%u\n", as.Width, as.Height); return 0;
}
