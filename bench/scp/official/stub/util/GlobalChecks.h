#pragma once
#include <stdexcept>
#include <string>
namespace stellar
{
// stands for the end of the process
struct Stopped : std::runtime_error
{
    using std::runtime_error::runtime_error;
};
[[noreturn]] inline void stopNow(char const* what) { throw Stopped(what); }
inline void dbgAbort() { stopNow("dbgAbort"); }
#define releaseAssert(e) (static_cast<bool>(e) ? void(0) : stellar::stopNow(#e))
#define releaseAssertOrThrow(e) releaseAssert(e)
#define dbgAssert(e) releaseAssert(e)
}
