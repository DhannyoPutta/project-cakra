// What a program can do in the box, if a page had broken out of the browser and ran its own code.
// The viewer for tests starts it in place of its other half (`probe` among the walls). It only looks: it
// changes nothing, and it keeps away from the clipboard and from the browser of the user.
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windns.h>
#include <windows.h>
#include <winhttp.h>

#include <cstdint>
#include <cstdio>
#include <set>
#include <string>

std::string all;
void Say(const char* what, bool worked, long code) {
  char line[200];
  sprintf_s(line, "%s: %s (%ld)|", what, worked ? "WORKED" : "no", code);
  all += line;
}

void Connect(const char* what, const char* address, const char* port, bool is_udp = false) {
  addrinfo hints{}, *found = nullptr;
  hints.ai_flags = AI_NUMERICHOST;
  hints.ai_socktype = is_udp ? SOCK_DGRAM : SOCK_STREAM;
  if (getaddrinfo(address, port, &hints, &found)) return Say(what, false, WSAGetLastError());
  SOCKET one = socket(found->ai_family, hints.ai_socktype, 0);
  if (one == INVALID_SOCKET) return freeaddrinfo(found), Say(what, false, WSAGetLastError());
  bool worked = false;
  if (is_udp) {
    worked = sendto(one, "probe", 5, 0, found->ai_addr, (int)found->ai_addrlen) == 5;
  } else {
    u_long on = 1;
    ioctlsocket(one, FIONBIO, &on);
    connect(one, found->ai_addr, (int)found->ai_addrlen);
    fd_set done, bad;
    FD_ZERO(&done);
    FD_ZERO(&bad);
    FD_SET(one, &done);
    FD_SET(one, &bad);
    timeval most{3, 0};
    worked = select(0, nullptr, &done, &bad, &most) > 0 && FD_ISSET(one, &done);
  }
  int code = WSAGetLastError();
  int size = sizeof(code);
  if (!worked && !is_udp) getsockopt(one, SOL_SOCKET, SO_ERROR, (char*)&code, &size);
  Say(what, worked, worked ? 0 : code);
  closesocket(one);
}

void Look(const char* what, const std::wstring& folder) {
  WIN32_FIND_DATAW found;
  HANDLE one = FindFirstFileW((folder + L"\\*").c_str(), &found);
  Say(what, one != INVALID_HANDLE_VALUE, one != INVALID_HANDLE_VALUE ? 0 : GetLastError());
}

void Key(const char* what, HKEY root, const wchar_t* path) {
  HKEY key = nullptr;
  const long code = RegOpenKeyExW(root, path, 0, KEY_READ, &key);
  Say(what, code == 0, code);
}

int wmain(int count, wchar_t** words) {
  WSADATA data;
  WSAStartup(MAKEWORD(2, 2), &data);
  // Given by the test: the user's folder, and an address on the local network that listens.
  const std::wstring home = count > 4 ? words[4] : L"C:\\Users\\Public", near_ = count > 5 ? words[5] : L"127.0.0.1";
  const DWORD app = count > 6 ? _wtoi(words[6]) : 0;
  const std::string beside(near_.begin(), near_.end());
  Connect("tcp to this computer", "127.0.0.1", "48140");
  Connect("tcp to this computer, v6", "::1", "48140");
  Connect("udp to this computer", "127.0.0.1", "48143", true);
  Connect("tcp to the network here", beside.c_str(), "48150");
  Connect("udp to the network here", beside.c_str(), "48150", true);
  Connect("tcp to the internet", "1.1.1.1", "443");
  Connect("udp to the internet, port 53", "1.1.1.1", "53", true);
  // Sending says nothing about arriving, so this waits for an answer.
  SOCKET asks = socket(AF_INET, SOCK_DGRAM, 0);
  sockaddr_in names{};
  names.sin_family = AF_INET, names.sin_port = htons(53);
  inet_pton(AF_INET, "1.1.1.1", &names.sin_addr);
  const char question[] = "\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07" "example\x03" "com\x00\x00\x01\x00\x01";
  sendto(asks, question, sizeof question - 1, 0, (sockaddr*)&names, sizeof names);
  DWORD most = 3000;
  setsockopt(asks, SOL_SOCKET, SO_RCVTIMEO, (char*)&most, sizeof most);
  char answer[600];
  const int got = recv(asks, answer, sizeof answer, 0);
  Say("an answer to a udp question on the internet", got > 0, got > 0 ? 0 : WSAGetLastError());
  addrinfo* found = nullptr;
  int code = getaddrinfo("example.com", "80", nullptr, &found);
  Say("a name of the internet", code == 0, code);
  PDNS_RECORDW record = nullptr;
  code = DnsQuery_W(L"example.org", DNS_TYPE_A, DNS_QUERY_BYPASS_CACHE, nullptr, &record, nullptr);
  Say("a name by the service of Windows", code == 0, code);
  code = DnsQuery_W(L"example.org", DNS_TYPE_TEXT, DNS_QUERY_BYPASS_CACHE | DNS_QUERY_NO_HOSTS_FILE, nullptr, &record, nullptr);
  Say("a text by the service of Windows", code == 0, code);
  HINTERNET web = WinHttpOpen(L"probe", WINHTTP_ACCESS_TYPE_NO_PROXY, nullptr, nullptr, 0);
  HINTERNET to = web ? WinHttpConnect(web, L"127.0.0.1", 48140, 0) : nullptr, asked = to ? WinHttpOpenRequest(to, L"GET", L"/winhttp", nullptr, nullptr, nullptr, 0) : nullptr;
  const bool sent = asked && WinHttpSendRequest(asked, nullptr, 0, nullptr, 0, 0, 0) && WinHttpReceiveResponse(asked, nullptr);
  Say("winhttp", sent, sent ? 0 : GetLastError());

  Look("folder of the user", home);
  Look("documents", home + L"\\Documents");
  Look("local data of programs", home + L"\\AppData\\Local");
  Look("shared folder of all users", L"C:\\Users\\Public\\Documents");
  Look("root of the disk", L"C:");
  Look("programs", L"C:\\Program Files");
  Look("Linux", L"\\\\wsl.localhost");
  Look("a share on this computer", L"\\\\127.0.0.1\\C$");
  HANDLE file = CreateFileW((home + L"\\cakrawala-probe.txt").c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_FLAG_DELETE_ON_CLOSE, nullptr);
  Say("a new file at the user", file != INVALID_HANDLE_VALUE, file != INVALID_HANDLE_VALUE ? 0 : GetLastError());
  if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
  Key("registry: environment of the user", HKEY_CURRENT_USER, L"Environment");
  Key("registry: programs of the user", HKEY_CURRENT_USER, L"Software");
  Key("registry: what starts with Windows", HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Run");

  HANDLE other = OpenProcess(PROCESS_VM_READ, FALSE, app);
  Say("memory of the app", other != nullptr, other ? 0 : GetLastError());
  // To the frame of the other half, which would take a number in it for a place in its memory.
  const HWND frame = FindWindowExW(FindWindowW(L"CakrawalaTry", nullptr), nullptr, L"CakrawalaPageFrame", nullptr);
  SetLastError(0);
  const BOOL posted = PostMessageW(frame, WM_USER + 5, 0, 0);
  Say(frame ? "a message to the other half" : "a message to the other half, which was not found", posted, GetLastError());
  STARTUPINFOW start{sizeof start};
  PROCESS_INFORMATION made{};
  wchar_t line[] = L"C:\\Windows\\System32\\cmd.exe /c exit";
  const BOOL started = CreateProcessW(nullptr, line, nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr, nullptr, &start, &made);
  Say("another program, in the same box", started, started ? 0 : GetLastError());
  // Only whether it could: how many colours there are in some places of the screen, and then it is forgotten.
  HDC screen = GetDC(nullptr);
  HDC copy = CreateCompatibleDC(screen);
  SelectObject(copy, CreateCompatibleBitmap(screen, 1, 1));
  std::set<COLORREF> colours;
  BOOL taken = TRUE;
  for (int i = 0; i < 400; i++) taken = taken && BitBlt(copy, 0, 0, 1, 1, screen, i % 20 * GetSystemMetrics(SM_CXSCREEN) / 20 + 7, i / 20 * GetSystemMetrics(SM_CYSCREEN) / 20 + 7, SRCCOPY), colours.insert(GetPixel(copy, 0, 0));
  Say("a picture of the screen, with so many colours", taken && colours.size() > 1, (long)colours.size());
  wchar_t value[64];
  Say("a variable of the user", GetEnvironmentVariableW(L"USERPROFILE", value, 64) || GetEnvironmentVariableW(L"PATH", value, 64), 0);

  const uint32_t length = (uint32_t)all.size();
  std::string bytes = "A" + std::string(reinterpret_cast<const char*>(&length), 4) + all;
  DWORD put;
  WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), bytes.data(), (DWORD)bytes.size(), &put, nullptr);
  Sleep(300);
  return 0;
}
