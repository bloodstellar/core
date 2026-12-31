#pragma once
#include "crypto/Hex.h"
#include <stdexcept>
namespace stellar::KeyUtils
{
template <typename T> std::string toStrKey(T const& k) { return binToHex(k.ed25519()); }
template <typename T> std::string toShortString(T const& k) { return hexAbbrev(k.ed25519()); }
template <typename T> T fromStrKey(std::string const&) { throw std::runtime_error("not needed"); }
}
