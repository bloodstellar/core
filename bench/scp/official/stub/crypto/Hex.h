#pragma once
#include "crypto/ByteSlice.h"
#include "xdr/Stellar-types.h"
namespace stellar
{
inline std::string binToHex(ByteSlice const& b)
{
    static char const* digits = "0123456789abcdef";
    std::string out;
    for (size_t i = 0; i < b.size(); i++)
    {
        out += digits[b.data()[i] >> 4];
        out += digits[b.data()[i] & 15];
    }
    return out;
}
inline std::string hexAbbrev(ByteSlice const& b) { return binToHex(b).substr(0, 6); }
}
