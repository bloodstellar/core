#pragma once
#include "crypto/ByteSlice.h"
#include "xdr/Stellar-types.h"
#include <CommonCrypto/CommonDigest.h>
namespace stellar
{
class SHA256
{
    CC_SHA256_CTX mState;

  public:
    SHA256() { CC_SHA256_Init(&mState); }
    void reset() { CC_SHA256_Init(&mState); }
    void add(ByteSlice const& b) { CC_SHA256_Update(&mState, b.data(), static_cast<CC_LONG>(b.size())); }
    uint256 finish()
    {
        uint256 out;
        CC_SHA256_Final(out.data(), &mState);
        return out;
    }
};
inline uint256 sha256(ByteSlice const& b)
{
    SHA256 h;
    h.add(b);
    return h.finish();
}
}
