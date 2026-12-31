#pragma once
#include <random>
namespace stellar
{
inline std::minstd_rand& getGlobalRandomEngine()
{
    static std::minstd_rand engine(1);
    return engine;
}
template <typename T> T rand_uniform(T lo, T hi)
{
    return std::uniform_int_distribution<T>(lo, hi)(getGlobalRandomEngine());
}
}
