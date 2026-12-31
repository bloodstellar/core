// Makes random runs of the official protocol code and records them. Half of the
// runs feed one node with statements that are partly nonsense, the other half
// are small networks that talk to each other, with liars among them. After each
// run, the functions about quorum sets are asked about a random set.
#include "recorder.h"
#include "scp/QuorumSetUtils.h"
#include <random>

using namespace stellar;

namespace
{
using Rng = std::mt19937_64;

uint64_t below(Rng& rng, uint64_t n) { return n == 0 ? 0 : rng() % n; }
bool chance(Rng& rng, unsigned percent) { return below(rng, 100) < percent; }
template <typename T> T const& pick(Rng& rng, std::vector<T> const& from) { return from[below(rng, from.size())]; }

NodeID nodeName(uint64_t seed, int i)
{
    NodeID id;
    id.type(PUBLIC_KEY_TYPE_ED25519);
    id.ed25519() = sha256("node " + std::to_string(seed) + " " + std::to_string(i));
    return id;
}

Value valueOf(std::string const& text) { return Value(text.begin(), text.end()); }

Hash hashOf(SCPQuorumSet const& set) { return sha256(xdr::xdr_to_opaque(set)); }

SCPQuorumSet randomSet(Rng& rng, std::vector<NodeID> nodes, int depth, bool strange)
{
    SCPQuorumSet set;
    std::shuffle(nodes.begin(), nodes.end(), rng);
    if (nodes.size() > 1 && chance(rng, 30))
    {
        nodes.resize(1 + below(rng, nodes.size()));
    }
    size_t at = 0;
    while (at < nodes.size())
    {
        if (depth < 3 && nodes.size() - at >= 1 && chance(rng, depth == 0 ? 25 : 15))
        {
            size_t take = 1 + below(rng, nodes.size() - at);
            std::vector<NodeID> part(nodes.begin() + at, nodes.begin() + at + take);
            set.innerSets.push_back(randomSet(rng, part, depth + 1, strange));
            at += take;
        }
        else
        {
            set.validators.push_back(nodes[at++]);
        }
    }
    uint32_t entries = set.validators.size() + set.innerSets.size();
    uint32_t majority = entries / 2 + 1;
    set.threshold = chance(rng, 60) ? majority : 1 + below(rng, entries);
    if (strange && chance(rng, 20))
    {
        switch (below(rng, 5))
        {
        case 0:
            set.threshold = 0;
            break;
        case 1:
            set.threshold = entries + 1 + below(rng, 3);
            break;
        case 2:
            if (!set.validators.empty())
            {
                set.validators.push_back(set.validators[0]);
            }
            break;
        case 3:
            set.innerSets.push_back(SCPQuorumSet{});
            break;
        case 4:
            for (int i = 0; i < 6; i++)
            {
                SCPQuorumSet outer;
                outer.threshold = 1;
                outer.innerSets.push_back(set);
                set = outer;
            }
            break;
        }
    }
    return set;
}

SCPQuorumSet saneSet(Rng& rng, std::vector<NodeID> const& nodes)
{
    while (true)
    {
        auto set = randomSet(rng, nodes, 0, false);
        char const* error = nullptr;
        if (isQuorumSetSane(set, false, error))
        {
            return set;
        }
    }
}

class RandomDriver : public SCPDriver
{
  public:
    Rng& mRng;
    Recorder mRecorder;
    SCP mSCP;
    std::map<Hash, SCPQuorumSetPtr> mSets;
    std::map<Value, ValidationLevel> mNominated, mBalloted;
    std::map<Value, Value> mRepairs;
    std::map<Value, std::chrono::milliseconds> mWaits;
    std::map<NodeID, uint64> mWeights;
    std::map<std::pair<uint64, int>, std::function<void()>> mTimers;
    std::vector<SCPEnvelope> mSent;
    uint64 mDrawMask = UINT64_MAX;
    uint32_t mUpgradeRounds = UINT32_MAX;
    bool mNewComposite = false;
    bool mStopped = false;

    RandomDriver(Rng& rng, NodeID const& id, bool validator, SCPQuorumSet const& set)
        : mRng(rng), mRecorder(*this), mSCP(mRecorder, id, validator, set)
    {
        store(mSCP.getLocalQuorumSet());
        mRecorder.start(mSCP, set);
    }

    void store(SCPQuorumSet const& set) { mSets[hashOf(set)] = std::make_shared<SCPQuorumSet>(set); }

    void signEnvelope(SCPEnvelope&) override {}
    SCPQuorumSetPtr getQSet(Hash const& h) override
    {
        auto it = mSets.find(h);
        return it == mSets.end() ? nullptr : it->second;
    }
    ValidationLevel validateValue(uint64, Value const& v, bool nomination) const override
    {
        auto const& known = nomination ? mNominated : mBalloted;
        auto it = known.find(v);
        return it == known.end() ? kFullyValidatedValue : it->second;
    }
    ValueWrapperPtr extractValidValue(uint64, Value const& v) override
    {
        auto it = mRepairs.find(v);
        return it == mRepairs.end() ? nullptr : wrapValue(it->second);
    }
    std::optional<std::chrono::milliseconds> getTxSetDownloadWaitTime(Value const& v) const override
    {
        auto it = mWaits.find(v);
        return it == mWaits.end() ? std::nullopt : std::make_optional(it->second);
    }
    std::chrono::milliseconds getTxSetDownloadTimeout() const override { return std::chrono::milliseconds(5000); }
    Value makeEmptyTxSetValueFromValue(Value const& v) const override
    {
        Value out = v;
        out.insert(out.begin(), 'E');
        return out;
    }
    bool isEmptyTxSetValue(Value const& v) const override { return !v.empty() && v[0] == 'E'; }
    bool isParallelTxSetDownloadEnabled() const override { return true; }
    bool protocolAllowsEmptyTxSetValues() const override { return true; }
    bool isEnvelopeReady(SCPEnvelope const&) const override { return true; }
    Hash getHashOf(std::vector<xdr::opaque_vec<>> const& all) const override
    {
        SHA256 h;
        for (auto const& v : all)
        {
            h.add(v);
        }
        return h.finish();
    }
    bool hasUpgrades(Value const& v) override { return !v.empty() && v.back() == 'u'; }
    ValueWrapperPtr stripAllUpgrades(Value const& v) override
    {
        Value out = v;
        if (hasUpgrades(v))
        {
            out.pop_back();
        }
        return wrapValue(out);
    }
    uint32_t getUpgradeNominationTimeoutLimit() const override { return mUpgradeRounds; }
    ValueWrapperPtr combineCandidates(uint64, ValueWrapperPtrSet const& candidates) override
    {
        Value best = (*candidates.rbegin())->getValue();
        if (mNewComposite)
        {
            best.push_back('+');
        }
        return wrapValue(best);
    }
    uint64 computeHashNode(uint64 s, Value const& prev, bool priority, int32_t round, NodeID const& node) override
    {
        auto full = SCPDriver::computeHashNode(s, prev, priority, round, node);
        return mDrawMask == UINT64_MAX ? full : full & mDrawMask;
    }
    uint64 computeValueHash(uint64 s, Value const& prev, int32_t round, Value const& v) override
    {
        auto full = SCPDriver::computeValueHash(s, prev, round, v);
        return mDrawMask == UINT64_MAX ? full : full & mDrawMask;
    }
    uint64 getNodeWeight(NodeID const& node, SCPQuorumSet const& set, bool own) const override
    {
        auto it = mWeights.find(node);
        return it == mWeights.end() ? SCPDriver::getNodeWeight(node, set, own) : it->second;
    }
    std::chrono::milliseconds computeTimeout(uint32 round, bool nomination) override
    {
        return std::chrono::milliseconds(std::min<uint64_t>(uint64_t(round) * (nomination ? 1000 : 1500), 1800000));
    }
    void emitEnvelope(SCPEnvelope const& e) override { mSent.push_back(e); }
    void setupTimer(uint64 slot, int timer, std::chrono::milliseconds, std::function<void()> cb) override
    {
        if (cb)
        {
            mTimers[{slot, timer}] = cb;
        }
        else
        {
            mTimers.erase({slot, timer});
        }
    }
    void stopTimer(uint64 slot, int timer) override { mTimers.erase({slot, timer}); }

    // nothing may be asked of a node that stopped
    template <typename F> void safely(F act)
    {
        if (mStopped)
        {
            return;
        }
        try
        {
            act();
        }
        catch (std::exception&)
        {
            mStopped = true;
        }
    }

    void fireTimer()
    {
        if (mTimers.empty())
        {
            return;
        }
        auto it = mTimers.begin();
        std::advance(it, below(mRng, mTimers.size()));
        auto cb = it->second;
        mTimers.erase(it);
        safely(cb);
    }

    void learn(std::vector<Value> const& pool)
    {
        auto const& v = pick(mRng, pool);
        static ValidationLevel const levels[] = {kInvalidValue, kMaybeValidNotCurrentValue, kStructurallyValidValue,
                                                 kStructurallyValidValue, kFullyValidatedValue, kFullyValidatedValue};
        auto level = levels[below(mRng, 6)];
        if (isEmptyTxSetValue(v) && level == kStructurallyValidValue)
        {
            level = kFullyValidatedValue;
        }
        if (level == kMaybeValidNotCurrentValue && chance(mRng, 70))
        {
            level = kFullyValidatedValue;
        }
        mBalloted[v] = level;
        mNominated[v] = chance(mRng, 80) ? level : kInvalidValue;
        if (chance(mRng, 30))
        {
            mRepairs[v] = pick(mRng, pool);
        }
        if (chance(mRng, 50))
        {
            mWaits[v] = std::chrono::milliseconds(below(mRng, 2) * 6000);
        }
        else
        {
            mWaits.erase(v);
        }
    }

    void setUp(std::vector<Value> const& pool, std::vector<NodeID> const& nodes)
    {
        if (chance(mRng, 40))
        {
            mDrawMask = below(mRng, 4);
        }
        if (chance(mRng, 25))
        {
            mUpgradeRounds = below(mRng, 3);
        }
        mNewComposite = chance(mRng, 20);
        for (auto const& node : nodes)
        {
            if (chance(mRng, 10))
            {
                uint64_t const some[] = {0, 0, mRng(), below(mRng, 5)};
                mWeights[node] = some[below(mRng, 4)];
            }
        }
        int facts = chance(mRng, 50) ? 0 : 1 + below(mRng, 3);
        for (int i = 0; i < facts; i++)
        {
            learn(pool);
        }
    }
};

// Statements of a node that says what it likes. It often repeats what another
// node said, because only then something happens.
class Talker
{
  public:
    Rng& mRng;
    std::vector<Value> const& mPool;
    std::map<std::pair<NodeID, uint64>, SCPStatement> mLast;

    Talker(Rng& rng, std::vector<Value> const& pool) : mRng(rng), mPool(pool) {}

    uint32_t counter()
    {
        static uint32_t const some[] = {0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5, UINT32_MAX - 1, UINT32_MAX};
        return some[below(mRng, chance(mRng, 85) ? 11 : 13)];
    }
    SCPBallot ballot(uint32_t least = 0)
    {
        return SCPBallot(std::max(least, counter()), pick(mRng, mPool));
    }
    xdr::xvector<Value> values()
    {
        std::set<Value> some;
        int n = below(mRng, 4);
        for (int i = 0; i < n; i++)
        {
            some.insert(pick(mRng, mPool));
        }
        xdr::xvector<Value> out(some.begin(), some.end());
        if (out.size() > 1 && chance(mRng, 3))
        {
            std::swap(out[0], out[1]);
        }
        if (!out.empty() && chance(mRng, 3))
        {
            out.push_back(out.back());
        }
        return out;
    }

    void raise(SCPStatement& st)
    {
        switch (st.pledges.type())
        {
        case SCP_ST_NOMINATE:
        {
            auto& nom = st.pledges.nominate();
            std::set<Value> votes(nom.votes.begin(), nom.votes.end()), accepted(nom.accepted.begin(), nom.accepted.end());
            if (chance(mRng, 60))
            {
                votes.insert(pick(mRng, mPool));
            }
            for (auto const& v : votes)
            {
                if (chance(mRng, 50))
                {
                    accepted.insert(v);
                }
            }
            nom.votes.assign(votes.begin(), votes.end());
            nom.accepted.assign(accepted.begin(), accepted.end());
            break;
        }
        case SCP_ST_PREPARE:
        {
            auto& p = st.pledges.prepare();
            switch (below(mRng, 7))
            {
            case 0:
                p.ballot.counter += p.ballot.counter < 1000 ? 1 : 0;
                break;
            case 1:
                p.prepared.activate() = p.ballot;
                break;
            case 2:
                p.prepared.activate() = p.ballot;
                p.nH = p.ballot.counter;
                break;
            case 3:
                p.prepared.activate() = p.ballot;
                p.nH = p.ballot.counter;
                p.nC = 1 + below(mRng, std::max<uint32_t>(p.nH, 1));
                break;
            case 4:
                p.ballot = ballot(p.ballot.counter);
                break;
            case 5:
                if (p.prepared)
                {
                    p.preparedPrime.activate() = *p.prepared;
                }
                p.prepared.activate() = ballot();
                break;
            case 6:
            {
                SCPStatement next;
                next.pledges.type(SCP_ST_CONFIRM);
                auto& c = next.pledges.confirm();
                c.ballot = p.ballot;
                c.nPrepared = p.prepared ? p.prepared->counter : counter();
                c.nH = p.nH ? p.nH : p.ballot.counter;
                c.nCommit = p.nC ? p.nC : c.nH;
                c.quorumSetHash = p.quorumSetHash;
                st.pledges = next.pledges;
                break;
            }
            }
            break;
        }
        case SCP_ST_CONFIRM:
        {
            auto& c = st.pledges.confirm();
            switch (below(mRng, 5))
            {
            case 0:
                c.ballot.counter += c.ballot.counter < 1000 ? 1 : 0;
                break;
            case 1:
                c.nPrepared = std::max(c.nPrepared, c.ballot.counter);
                break;
            case 2:
                c.nH = c.ballot.counter;
                break;
            case 3:
                c.ballot = SCPBallot(UINT32_MAX, c.ballot.value);
                c.nPrepared = UINT32_MAX;
                break;
            case 4:
            {
                SCPStatement next;
                next.pledges.type(SCP_ST_EXTERNALIZE);
                auto& e = next.pledges.externalize();
                e.commit = SCPBallot(c.nCommit, c.ballot.value);
                e.nH = c.nH;
                e.commitQuorumSetHash = c.quorumSetHash;
                st.pledges = next.pledges;
                break;
            }
            }
            break;
        }
        case SCP_ST_EXTERNALIZE:
            break;
        }
    }

    SCPStatement invent()
    {
        SCPStatement st;
        auto kind = below(mRng, 100);
        if (kind < 25)
        {
            st.pledges.type(SCP_ST_NOMINATE);
            auto& nom = st.pledges.nominate();
            nom.votes = values();
            nom.accepted = values();
        }
        else if (kind < 65)
        {
            st.pledges.type(SCP_ST_PREPARE);
            auto& p = st.pledges.prepare();
            p.ballot = ballot();
            if (chance(mRng, 60))
            {
                p.prepared.activate() = ballot();
            }
            if (chance(mRng, 25))
            {
                p.preparedPrime.activate() = ballot();
            }
            if (chance(mRng, 40))
            {
                p.nH = counter();
            }
            if (chance(mRng, 30))
            {
                p.nC = counter();
            }
        }
        else if (kind < 90)
        {
            st.pledges.type(SCP_ST_CONFIRM);
            auto& c = st.pledges.confirm();
            c.ballot = ballot();
            c.nPrepared = counter();
            c.nCommit = counter();
            c.nH = std::max(c.nCommit, counter());
        }
        else
        {
            st.pledges.type(SCP_ST_EXTERNALIZE);
            auto& e = st.pledges.externalize();
            e.commit = ballot();
            e.nH = std::max(e.commit.counter, counter());
        }
        return st;
    }

    SCPEnvelope say(NodeID const& who, uint64 slot, Hash const& set, std::vector<SCPEnvelope> const& heard)
    {
        SCPStatement st;
        auto before = mLast.find({who, slot});
        auto dice = below(mRng, 100);
        if (dice < 45 && !heard.empty())
        {
            size_t back = std::min<size_t>(heard.size(), 1 + below(mRng, 6));
            st = heard[heard.size() - back].statement;
            if (chance(mRng, 45))
            {
                raise(st);
            }
        }
        else if (dice < 80 && before != mLast.end())
        {
            st = before->second;
            raise(st);
        }
        else
        {
            st = invent();
        }
        st.nodeID = who;
        st.slotIndex = slot;
        switch (st.pledges.type())
        {
        case SCP_ST_PREPARE:
            st.pledges.prepare().quorumSetHash = set;
            break;
        case SCP_ST_CONFIRM:
            st.pledges.confirm().quorumSetHash = set;
            break;
        case SCP_ST_EXTERNALIZE:
            st.pledges.externalize().commitQuorumSetHash = set;
            break;
        case SCP_ST_NOMINATE:
            st.pledges.nominate().quorumSetHash = set;
            break;
        }
        mLast[{who, slot}] = st;
        SCPEnvelope e;
        e.statement = st;
        return e;
    }
};

// whether a node could have sent this itself, as it only ever goes back to such
bool isOwn(SCPStatement const& st)
{
    auto less = [](SCPBallot const& a, SCPBallot const& b) {
        return std::tie(a.counter, a.value) < std::tie(b.counter, b.value);
    };
    switch (st.pledges.type())
    {
    case SCP_ST_PREPARE:
    {
        auto const& p = st.pledges.prepare();
        return p.ballot.counter > 0 && !(p.preparedPrime && !p.prepared) &&
               !(p.preparedPrime && (!less(*p.preparedPrime, *p.prepared) || p.preparedPrime->value == p.prepared->value)) &&
               (p.nH == 0 || (p.prepared && p.nH <= p.prepared->counter && p.nH <= p.ballot.counter)) && p.nC <= p.nH;
    }
    case SCP_ST_CONFIRM:
    {
        auto const& c = st.pledges.confirm();
        return c.nCommit > 0 && c.nCommit <= c.nH && c.nH <= c.ballot.counter && c.nPrepared > 0;
    }
    case SCP_ST_EXTERNALIZE:
        return st.pledges.externalize().commit.counter > 0;
    default:
        return true;
    }
}

std::vector<Value> somePool(Rng& rng)
{
    std::vector<Value> pool;
    int n = 1 + below(rng, 4);
    static char const* names[] = {"a", "bb", "c", "dddd", "e"};
    for (int i = 0; i < n; i++)
    {
        std::string name = names[i];
        if (chance(rng, 25))
        {
            name += "u";
        }
        pool.push_back(valueOf(name));
    }
    if (chance(rng, 3))
    {
        pool.push_back(Value{});
    }
    return pool;
}

// one node among nodes that say what they like
void single(uint64_t seed)
{
    Rng rng(seed);
    int others = 1 + below(rng, 5);
    std::vector<NodeID> nodes;
    for (int i = 0; i <= others; i++)
    {
        nodes.push_back(nodeName(seed, i));
    }
    auto pool = somePool(rng);
    auto me = nodes[0];
    RandomDriver node(rng, me, chance(rng, 90), saneSet(rng, nodes));
    node.setUp(pool, nodes);
    Talker talker(rng, pool);
    std::vector<Hash> sets;
    for (int i = 0; i <= others; i++)
    {
        auto set = randomSet(rng, nodes, 0, chance(rng, 15));
        if (chance(rng, 95))
        {
            node.store(set);
        }
        sets.push_back(i == 0 ? node.mSCP.getLocalNode()->getQuorumSetHash() : hashOf(set));
    }
    auto previous = chance(rng, 97) ? valueOf("previous") : Value{};
    std::vector<uint64> slots{1 + below(rng, 5)};
    if (chance(rng, 20))
    {
        slots.push_back(slots[0] + 1);
    }
    if (chance(rng, 10))
    {
        std::vector<SCPEnvelope> none;
        auto e = talker.say(me, slots[0], sets[0], none);
        if (isOwn(e.statement))
        {
            node.safely([&]() { node.mRecorder.restore(slots[0], node.wrapEnvelope(e)); });
        }
    }
    int steps = 5 + below(rng, 60);
    for (int i = 0; i < steps && !node.mStopped; i++)
    {
        auto slot = pick(rng, slots);
        auto dice = below(rng, 100);
        if (dice < 78)
        {
            int who = chance(rng, 97) ? 1 + below(rng, others) : 0;
            auto e = talker.say(nodes[who], slot, sets[who], node.mSent);
            node.safely([&]() { node.mRecorder.receive(e); });
        }
        else if (dice < 86)
        {
            node.fireTimer();
        }
        else if (dice < 92)
        {
            if (node.mSCP.isValidator())
            {
                auto const& v = pick(rng, pool);
                node.safely([&]() { node.mRecorder.nominate(slot, v, previous, chance(rng, 20)); });
            }
        }
        else if (dice < 95)
        {
            auto const& v = pick(rng, pool);
            node.safely([&]() { node.mRecorder.bump(slot, v, chance(rng, 50)); });
        }
        else if (dice < 96)
        {
            node.safely([&]() { node.mRecorder.stopNomination(slot); });
        }
        else if (dice < 99)
        {
            node.learn(pool);
        }
        else
        {
            // its own set a node always knows
            int who = 1 + below(rng, others);
            if (sets[who] != sets[0])
            {
                node.mSets.erase(sets[who]);
            }
        }
    }
}

// some nodes that follow the protocol, and some that say what they like
void network(uint64_t seed)
{
    Rng rng(seed);
    int honest = 1 + below(rng, 5);
    int liars = below(rng, 3);
    std::vector<NodeID> nodes;
    for (int i = 0; i < honest + liars; i++)
    {
        nodes.push_back(nodeName(seed, i));
    }
    auto pool = somePool(rng);
    bool same = chance(rng, 60);
    auto common = saneSet(rng, nodes);
    std::vector<std::unique_ptr<RandomDriver>> drivers;
    std::vector<SCPQuorumSet> sets;
    for (int i = 0; i < honest; i++)
    {
        auto set = same ? common : saneSet(rng, nodes);
        drivers.push_back(std::make_unique<RandomDriver>(rng, nodes[i], chance(rng, 95), set));
        sets.push_back(drivers.back()->mSCP.getLocalQuorumSet());
    }
    for (int i = 0; i < liars; i++)
    {
        sets.push_back(same ? common : randomSet(rng, nodes, 0, chance(rng, 10)));
    }
    std::vector<Hash> hashes;
    for (auto const& set : sets)
    {
        hashes.push_back(hashOf(set));
    }
    bool calm = chance(rng, 60);
    for (auto& d : drivers)
    {
        for (auto const& set : sets)
        {
            d->store(set);
        }
        if (!calm)
        {
            d->setUp(pool, nodes);
        }
    }
    Talker talker(rng, pool);
    auto previous = valueOf("previous");
    uint64 slot = 1 + below(rng, 100);
    std::vector<SCPEnvelope> said;
    std::vector<size_t> taken(honest, 0);
    std::vector<std::vector<size_t>> waiting(honest);
    auto collect = [&]() {
        for (int i = 0; i < honest; i++)
        {
            auto const& sent = drivers[i]->mSent;
            for (; taken[i] < sent.size(); taken[i]++)
            {
                said.push_back(sent[taken[i]]);
                for (int j = 0; j < honest; j++)
                {
                    if (j != i && chance(rng, 95))
                    {
                        waiting[j].push_back(said.size() - 1);
                    }
                }
            }
        }
    };
    for (auto& d : drivers)
    {
        if (d->mSCP.isValidator() && chance(rng, 90))
        {
            auto const& v = pick(rng, pool);
            d->safely([&]() { d->mRecorder.nominate(slot, v, previous, false); });
        }
    }
    collect();
    int steps = 20 + below(rng, 60 * honest);
    int lies = liars > 0 ? 5 + below(rng, 25) : 0;
    for (int i = 0; i < steps; i++)
    {
        int who = below(rng, honest);
        auto& d = *drivers[who];
        if (d.mStopped)
        {
            continue;
        }
        if (chance(rng, lies))
        {
            int liar = honest + below(rng, liars);
            auto e = talker.say(nodes[liar], slot, hashes[liar], said);
            d.safely([&]() { d.mRecorder.receive(e); });
        }
        else if (!waiting[who].empty() && chance(rng, 92))
        {
            auto& w = waiting[who];
            size_t at = chance(rng, 70) ? 0 : below(rng, w.size());
            auto e = said[w[at]];
            if (chance(rng, 95))
            {
                w.erase(w.begin() + at);
            }
            d.safely([&]() { d.mRecorder.receive(e); });
        }
        else if (chance(rng, 60))
        {
            d.fireTimer();
        }
        else if (!calm)
        {
            d.learn(pool);
        }
        collect();
    }
}

void putNodes(std::string& out, std::vector<NodeID> const& nodes)
{
    put(out, uint32_t(nodes.size()));
    for (auto const& node : nodes)
    {
        putXdr(out, node);
    }
}

// a set of many levels, some of which hold only other sets
SCPQuorumSet deepSet(Rng& rng, std::vector<NodeID> nodes, int depth)
{
    SCPQuorumSet set;
    size_t at = 0;
    // one level more than allowed
    bool deeper = depth < 5;
    bool onlySets = deeper && nodes.size() > 1 && chance(rng, 40);
    while (at < nodes.size())
    {
        if (deeper && (onlySets || chance(rng, 30)))
        {
            size_t take = 1 + below(rng, nodes.size() - at);
            std::vector<NodeID> part(nodes.begin() + at, nodes.begin() + at + take);
            set.innerSets.push_back(deepSet(rng, part, depth + 1));
            at += take;
        }
        else
        {
            set.validators.push_back(nodes[at++]);
        }
    }
    set.threshold = 1 + below(rng, set.validators.size() + set.innerSets.size());
    return set;
}

// asks the functions about quorum sets, without any protocol
void sets(uint64_t seed)
{
    Rng rng(seed);
    std::vector<NodeID> nodes;
    int count = 1 + below(rng, 12);
    for (int i = 0; i < count; i++)
    {
        nodes.push_back(nodeName(seed, i));
    }
    std::shuffle(nodes.begin(), nodes.end(), rng);
    auto set = chance(rng, 80) ? deepSet(rng, nodes, 0) : randomSet(rng, nodes, 0, true);
    auto who = pick(rng, nodes);
    std::set<NodeID> some;
    int percent = below(rng, 101);
    for (auto const& node : nodes)
    {
        if (chance(rng, percent))
        {
            some.insert(node);
        }
    }
    std::string out;
    put(out, uint32_t(5));
    putXdr(out, set);
    putXdr(out, who);
    std::vector<NodeID> list(some.begin(), some.end());
    putNodes(out, list);
    char const* error = nullptr;
    bool sane = isQuorumSetSane(set, false, error);
    put(out, sane);
    put(out, isQuorumSetSane(set, true, error));
    if (sane)
    {
        auto normal = set, without = set;
        normalizeQSet(normal, nullptr);
        normalizeQSet(without, &who);
        putXdr(out, normal);
        putXdr(out, without);
        put(out, LocalNode::isQuorumSlice(set, list));
        put(out, LocalNode::isVBlocking(set, list));
        putNodes(out, LocalNode::findClosestVBlocking(set, some, nullptr));
        putNodes(out, LocalNode::findClosestVBlocking(set, some, &who));
        SCPQuorumSet alone;
        alone.threshold = 1;
        alone.validators.push_back(who);
        RandomDriver driver(rng, who, true, alone);
        put(out, driver.SCPDriver::getNodeWeight(who, set, false));
        driver.mRecorder.mOut.clear();
    }
    fwrite(out.data(), 1, out.size(), traceFile());
}
}

int main(int argc, char** argv)
{
    uint64_t from = strtoull(argv[1], nullptr, 10), to = strtoull(argv[2], nullptr, 10);
    for (uint64_t seed = from; seed < to; seed++)
    {
        seed % 2 ? single(seed) : network(seed);
        sets(seed);
    }
    fclose(traceFile());
}
