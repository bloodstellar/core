#pragma once
#include <string>
#define CLOG_TRACE(p, ...) ((void)0)
#define CLOG_DEBUG(p, ...) ((void)0)
#define CLOG_INFO(p, ...) ((void)0)
#define CLOG_WARNING(p, ...) ((void)0)
#define CLOG_ERROR(p, ...) ((void)0)
#define CLOG_FATAL(p, ...) ((void)0)
namespace stellar
{
struct Logging
{
    static bool logDebug(char const*) { return false; }
    static bool logTrace(char const*) { return false; }
};
}
