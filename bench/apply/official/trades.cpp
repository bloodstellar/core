// Works out trades with the unchanged arithmetic of stellar-core, on numbers that follow from
// the number of a block, and prints a hash of all that comes out of each block. bench/apply/trades.blood
// does the same with the arithmetic of this project.
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <stdexcept>
#include <vector>

#include "util/numeric.h"
#include "util/numeric128.h"

#define ZoneScoped

namespace stellar
{
struct Price { int32_t n; int32_t d; };
enum class ProtocolVersion : uint32_t { V_29 = 29 };
enum class RoundingType { NORMAL, PATH_PAYMENT_STRICT_SEND, PATH_PAYMENT_STRICT_RECEIVE };
struct ExchangeResult { int64_t numWheatReceived; int64_t numSheepSend; bool reduced; };
struct ExchangeResultV10 { int64_t numWheatReceived; int64_t numSheepSend; bool wheatStays; };

static bool protocolVersionStartsFrom(uint32_t version, ProtocolVersion first) { return version >= static_cast<uint32_t>(first); }

ExchangeResultV10 exchangeV10WithoutPriceErrorThresholds(uint32_t, Price, int64_t, int64_t, int64_t, int64_t, RoundingType);
ExchangeResultV10 applyPriceErrorThresholds(Price, int64_t, int64_t, bool, RoundingType);

#include "taken.inc"
}

using namespace stellar;

static const int64_t MOST = INT64_MAX;
// what comes out where stellar-core gives up
static const int64_t STOP = -7777777;

struct Luck
{
  uint64_t state;

  uint64_t next()
  {
    state += 0x9E3779B97F4A7C15ull;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBull;
    return z ^ (z >> 31);
  }

  // small ones, where rounding decides, and those next to what does not fit any more
  int64_t amount()
  {
    uint64_t kind = next() % 16, r = next();
    if (kind < 4) return 1 + static_cast<int64_t>(r % 200);
    if (kind == 4) return 0;
    if (kind == 5) return MOST;
    if (kind < 8) return MOST - static_cast<int64_t>(r % 5);
    if (kind < 10) return 1 + static_cast<int64_t>(r % 1000000000000ull);
    if (kind < 12) return MOST / (1 + static_cast<int64_t>(r & 255)) - static_cast<int64_t>((r >> 8) % 3);
    if (kind < 14) return static_cast<int64_t>(r >> 1);
    if (kind == 14) return 1 + static_cast<int64_t>(r % 10000);
    return static_cast<int64_t>(r >> (1 + next() % 62));
  }

  Price price()
  {
    const int32_t top = INT32_MAX;
    uint64_t kind = next() % 8, r = next();
    uint64_t low = r & 0xffffffff, high = r >> 32;
    if (kind < 3) return {static_cast<int32_t>(1 + low % 60), static_cast<int32_t>(1 + high % 60)};
    if (kind < 5) return {static_cast<int32_t>(1 + low % 1000000), static_cast<int32_t>(1 + high % 1000000)};
    if (kind == 5) return {top - static_cast<int32_t>(low % 3), top - static_cast<int32_t>(high % 3)};
    if (kind == 6)
    {
      int32_t small = static_cast<int32_t>(1 + low % 5), large = top - static_cast<int32_t>(high % 3);
      if (next() % 2 == 0) return {small, large};
      return {large, small};
    }
    return {static_cast<int32_t>(1 + low % top), static_cast<int32_t>(1 + high % top)};
  }
};

struct Sum
{
  Luck luck;
  uint64_t hash = 1469598103934665603ull;

  void add(int64_t value) { hash = (hash ^ static_cast<uint64_t>(value)) * 1099511628211ull; }

  void add(ExchangeResultV10 deal)
  {
    add(deal.numWheatReceived);
    add(deal.numSheepSend);
    add(deal.wheatStays);
  }

  template <typename F> void attempt(F work)
  {
    try { work(); } catch (std::exception const&) { add(STOP); }
  }

  void deal()
  {
    Price price = luck.price();
    int64_t a = luck.amount(), b = luck.amount(), c = luck.amount(), d = luck.amount();
    auto rounding = static_cast<RoundingType>(luck.next() % 3);
    uint32_t version = 28 + static_cast<uint32_t>(luck.next() % 3);
    if (luck.next() % 4 == 0) b = a;
    attempt([&] { add(exchangeV10WithoutPriceErrorThresholds(version, price, a, b, c, d, rounding)); });
    attempt([&] { add(exchangeV10(version, price, a, b, c, d, rounding)); });
  }

  // an offer that someone takes: it is cut to what it can still trade, before and after
  void crossing()
  {
    Price price = luck.price();
    int64_t offered = luck.amount(), have = luck.amount(), room = luck.amount();
    int64_t want = luck.amount(), pay = luck.amount();
    auto rounding = static_cast<RoundingType>(luck.next() % 3);
    uint32_t version = 28 + static_cast<uint32_t>(luck.next() % 3);
    if (rounding == RoundingType::PATH_PAYMENT_STRICT_SEND) want = MOST;
    if (rounding == RoundingType::PATH_PAYMENT_STRICT_RECEIVE) pay = MOST;
    if (luck.next() % 4 == 0 && rounding != RoundingType::PATH_PAYMENT_STRICT_SEND) want = offered;
    attempt([&] {
      int64_t left = adjustOffer(version, price, std::min(offered, have), room);
      add(left);
      auto deal = exchangeV10(version, price, std::min(left, have), want, pay, room, rounding);
      add(deal);
      if (!deal.wheatStays) return;
      add(adjustOffer(version, price, std::min(left - deal.numWheatReceived, have - deal.numWheatReceived), room - deal.numSheepSend));
    });
  }

  void old_deal()
  {
    Price price = luck.price();
    int64_t wheat = luck.amount(), receive = luck.amount(), send = luck.amount();
    bool third = luck.next() % 2 == 0;
    attempt([&] {
      auto deal = third ? exchangeV3(wheat, price, receive, send) : exchangeV2(wheat, price, receive, send);
      add(deal.numWheatReceived);
      add(deal.numSheepSend);
      add(deal.reduced);
    });
  }

  void pool()
  {
    int64_t into = std::max<int64_t>(luck.amount(), 1), from = std::max<int64_t>(luck.amount(), 1), much = luck.amount();
    bool sends = luck.next() % 2 == 0;
    int64_t sent = 0, received = 0;
    bool works = sends
      ? exchangeWithPool(into, much, sent, from, MOST, received, 30, RoundingType::PATH_PAYMENT_STRICT_SEND)
      : exchangeWithPool(into, MOST, sent, from, much, received, 30, RoundingType::PATH_PAYMENT_STRICT_RECEIVE);
    if (!works) return add(STOP);
    add(sent);
    add(received);
  }

  void parts()
  {
    int64_t a = luck.amount(), b = luck.amount(), c = std::max<int64_t>(luck.amount(), 1), result = 0;
    bool up = luck.next() % 2 == 0;
    add(bigDivide(result, a, b, c, up ? ROUND_UP : ROUND_DOWN) ? result : STOP);
    add(static_cast<int64_t>(bigSquareRoot(static_cast<uint64_t>(a), static_cast<uint64_t>(b))));
  }

  void gift()
  {
    Price price = luck.price();
    add(offerCanClearForZero(price, static_cast<int64_t>(luck.next() % 104)));
  }

  void one()
  {
    uint64_t kind = luck.next() % 10;
    if (kind < 4) return deal();
    if (kind < 6) return crossing();
    if (kind == 6) return old_deal();
    if (kind == 7) return pool();
    if (kind == 8) return parts();
    gift();
  }
};

int main(int argc, char** argv)
{
  if (argc != 4)
  {
    fprintf(stderr, "usage: trades FIRST COUNT SIZE\n");
    return 1;
  }
  uint64_t first = strtoull(argv[1], nullptr, 10), count = strtoull(argv[2], nullptr, 10), size = strtoull(argv[3], nullptr, 10);
  for (uint64_t block = first; block < first + count; ++block)
  {
    Sum sum{{block * 0xD1342543DE82EF95ull}};
    for (uint64_t i = 0; i < size; ++i) sum.one();
    printf("%llu %llu\n", static_cast<unsigned long long>(block), static_cast<unsigned long long>(sum.hash));
  }
}
