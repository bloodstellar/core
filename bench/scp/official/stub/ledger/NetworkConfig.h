#pragma once
#include <cstdint>
namespace stellar
{
template <uint32_t Initial, uint32_t Increment> struct Timeouts
{
    static constexpr uint32_t NOMINATION_TIMEOUT_INITIAL_MILLISECONDS = Initial;
    static constexpr uint32_t NOMINATION_TIMEOUT_INCREMENT_MILLISECONDS = Increment;
    static constexpr uint32_t BALLOT_TIMEOUT_INITIAL_MILLISECONDS = Initial;
    static constexpr uint32_t BALLOT_TIMEOUT_INCREMENT_MILLISECONDS = Increment;
};
using MinimumSorobanNetworkConfig = Timeouts<750, 750>;
using InitialSorobanNetworkConfig = Timeouts<1000, 1000>;
using MaximumSorobanNetworkConfig = Timeouts<2500, 2000>;
}
