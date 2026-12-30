#ifndef RUNNER_TEXT_H_
#define RUNNER_TEXT_H_

#include <string>
#include <string_view>

// Windows has its letters in UTF-16, Dart gives and wants UTF-8.
std::wstring Wide(std::string_view text);
std::string Narrow(std::wstring_view text);

// What a variable of the system says, or nothing.
std::wstring Variable(const wchar_t* name);

#endif  // RUNNER_TEXT_H_
