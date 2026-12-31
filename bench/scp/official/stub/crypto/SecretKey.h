#pragma once
#include "crypto/KeyUtils.h"
#include "crypto/SHA.h"
#include "util/XDROperators.h"
namespace stellar
{
// The protocol never looks at keys or signatures, only at names. So a name is a
// hash of the seed here, and a signature a hash of the message.
class SecretKey
{
    PublicKey mKey;

  public:
    static SecretKey fromSeed(ByteSlice const& seed)
    {
        SecretKey k;
        k.mKey.type(PUBLIC_KEY_TYPE_ED25519);
        k.mKey.ed25519() = sha256(seed);
        return k;
    }
    PublicKey const& getPublicKey() const { return mKey; }
    Signature sign(ByteSlice const& message) const
    {
        SHA256 h;
        h.add(mKey.ed25519());
        h.add(message);
        auto half = h.finish();
        Signature s;
        s.assign(half.begin(), half.end());
        return s;
    }
};
}
