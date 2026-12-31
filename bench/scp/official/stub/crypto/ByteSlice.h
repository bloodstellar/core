#pragma once
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>
#include <xdrpp/types.h>
namespace stellar
{
class ByteSlice
{
    void const* mData;
    size_t const mSize;

  public:
    unsigned char const* data() const { return static_cast<unsigned char const*>(mData); }
    size_t size() const { return mSize; }
    template <uint32_t N> ByteSlice(xdr::opaque_array<N> const& a) : mData(a.data()), mSize(a.size()) {}
    ByteSlice(std::vector<uint8_t> const& b) : mData(b.data()), mSize(b.size()) {}
    ByteSlice(std::string const& b) : mData(b.data()), mSize(b.size()) {}
    ByteSlice(char const* s) : mData(s), mSize(strlen(s)) {}
    ByteSlice(void const* d, size_t n) : mData(d), mSize(n) {}
};
}
