#pragma once
// Stands between the official protocol code and the driver of a test. It passes
// every call on and writes down what the protocol was asked, what it was told
// and what it did, so that another implementation can be given the same.
#include "crypto/SHA.h"
#include "scp/LocalNode.h"
#include "scp/SCP.h"
#include "scp/Slot.h"
#include "util/XDROperators.h"
#include "xdrpp/marshal.h"
#include <cstdio>
#include <cstdlib>
#include <string>

namespace stellar
{
inline void put(std::string& out, uint32_t v)
{
    char b[4] = {char(v >> 24), char(v >> 16), char(v >> 8), char(v)};
    out.append(b, 4);
}
inline void put(std::string& out, uint64_t v)
{
    put(out, uint32_t(v >> 32));
    put(out, uint32_t(v));
}
inline void put(std::string& out, bool v) { put(out, uint32_t(v ? 1 : 0)); }
template <typename T> void putXdr(std::string& out, T const& v)
{
    auto bytes = xdr::xdr_to_opaque(v);
    out.append(reinterpret_cast<char const*>(bytes.data()), bytes.size());
}
inline void putBlock(std::string& out, std::string const& block)
{
    put(out, uint32_t(block.size()));
    out += block;
}
inline FILE*& traceFile()
{
    static FILE* f = nullptr;
    if (!f)
    {
        char const* path = getenv("SCP_TRACE");
        f = fopen(path ? path : "/dev/null", "wb");
    }
    return f;
}

enum StepKind : uint32_t
{
    RECEIVE = 1,
    NOMINATE = 2,
    BUMP = 3,
    RUN_OUT = 4,
    RESTORE = 5,
    STOP_NOMINATION = 6,
};

class Recorder : public SCPDriver
{
  public:
    SCPDriver& mInner;
    SCP* mScp = nullptr;
    std::string mOut, mAnswers, mEffects;
    uint32_t mAnswerCount = 0;
    int mDepth = 0;
    bool mStopped = false;
    std::map<Hash, std::string> mSets;
    std::map<std::pair<uint64, Value>, std::string> mValues;
    std::set<NodeID> mNodes;

    explicit Recorder(SCPDriver& inner) : mInner(inner) {}
    ~Recorder() { flush(); }

    void flush()
    {
        fwrite(mOut.data(), 1, mOut.size(), traceFile());
        mOut.clear();
    }

    void start(SCP& scp, SCPQuorumSet const& given)
    {
        mScp = &scp;
        auto local = scp.getLocalNode();
        put(mOut, uint32_t(1));
        putXdr(mOut, local->getNodeID());
        put(mOut, local->isValidator());
        putXdr(mOut, given);
        putXdr(mOut, local->getQuorumSet());
        putXdr(mOut, local->getQuorumSetHash());
        LocalNode::forAllNodes(local->getQuorumSet(), [&](NodeID const& n) {
            mNodes.insert(n);
            return true;
        });
    }

    // what the driver knows, as far as it changed

    void noteSet(Hash const& hash)
    {
        std::string answer;
        auto set = mInner.getQSet(hash);
        put(answer, set != nullptr);
        if (set)
        {
            putXdr(answer, *set);
        }
        auto& known = mSets[hash];
        if (known != answer)
        {
            known = answer;
            put(mOut, uint32_t(2));
            putXdr(mOut, hash);
            mOut += answer;
        }
    }

    void putValue(std::string& out, Value const& v, bool there, std::set<Value>& more)
    {
        put(out, there);
        if (there)
        {
            putXdr(out, v);
            more.insert(v);
        }
    }

    void noteValue(uint64 slot, Value const& v, std::set<Value>& more)
    {
        std::string answer;
        auto nominated = mInner.validateValue(slot, v, true);
        auto balloted = mInner.validateValue(slot, v, false);
        put(answer, uint32_t(nominated));
        put(answer, uint32_t(balloted));
        auto other = mInner.extractValidValue(slot, v);
        putValue(answer, other ? other->getValue() : Value{}, other != nullptr, more);
        bool gives = false;
        Value empty;
        if (balloted == SCPDriver::kStructurallyValidValue)
        {
            auto waited = mInner.getTxSetDownloadWaitTime(v);
            if (!waited || *waited >= mInner.getTxSetDownloadTimeout())
            {
                gives = true;
                empty = mInner.makeEmptyTxSetValueFromValue(v);
            }
        }
        putValue(answer, empty, gives, more);
        bool upgrades = false;
        Value plain;
        try
        {
            upgrades = mInner.hasUpgrades(v);
            if (upgrades)
            {
                auto stripped = mInner.stripAllUpgrades(v);
                plain = stripped ? stripped->getValue() : v;
            }
        }
        catch (Stopped&)
        {
        }
        putValue(answer, plain, upgrades, more);
        auto& known = mValues[{slot, v}];
        if (known != answer)
        {
            known = answer;
            put(mOut, uint32_t(3));
            put(mOut, uint64_t(slot));
            putXdr(mOut, v);
            mOut += answer;
        }
    }

    void noteValues(uint64 slot, std::set<Value> values)
    {
        for (auto const& known : mValues)
        {
            if (known.first.first == slot)
            {
                values.insert(known.first.second);
            }
        }
        std::set<Value> done;
        while (!values.empty())
        {
            Value v = *values.begin();
            values.erase(values.begin());
            if (done.insert(v).second)
            {
                std::set<Value> more;
                noteValue(slot, v, more);
                for (auto const& m : more)
                {
                    if (!done.count(m))
                    {
                        values.insert(m);
                    }
                }
            }
        }
    }

    // steps

    template <typename F> bool step(StepKind kind, uint64 slot, std::string const& input, std::set<Value> const& values, F act)
    {
        if (mDepth > 0)
        {
            return act();
        }
        for (auto const& s : mSets)
        {
            noteSet(s.first);
        }
        // a node without a ballot says so with an empty value
        auto asked = values;
        asked.insert(Value{});
        noteValues(slot, asked);
        mAnswers.clear();
        mEffects.clear();
        mAnswerCount = 0;
        uint32_t result = 2;
        mDepth++;
        std::exception_ptr error;
        try
        {
            result = act() ? 1 : 0;
        }
        catch (std::exception&)
        {
            error = std::current_exception();
            mStopped = true;
        }
        mDepth--;
        put(mOut, uint32_t(4));
        put(mOut, uint32_t(kind));
        put(mOut, uint64_t(slot));
        mOut += input;
        put(mOut, mAnswerCount);
        mOut += mAnswers;
        put(mOut, result);
        putBlock(mOut, mEffects);
        putBlock(mOut, error ? std::string() : digest(state(slot)));
        if (error)
        {
            std::rethrow_exception(error);
        }
        return result == 1;
    }

    SCP::EnvelopeState receive(SCPEnvelope const& e)
    {
        auto const& st = e.statement;
        mNodes.insert(st.nodeID);
        noteSetOf(st);
        std::string input;
        putXdr(input, e);
        auto values = Slot::getStatementValues(st);
        auto done = step(RECEIVE, st.slotIndex, input, {values.begin(), values.end()}, [&]() {
            return mScp->receiveEnvelope(wrapEnvelope(e)) == SCP::EnvelopeState::VALID;
        });
        return done ? SCP::EnvelopeState::VALID : SCP::EnvelopeState::INVALID;
    }

    void noteSetOf(SCPStatement const& st) { mSets.insert({Slot::getCompanionQuorumSetHashFromStatement(st), "?"}); }

    bool nominate(uint64 slot, Value const& v, Value const& previous, bool timedOut)
    {
        std::string input;
        putXdr(input, v);
        putXdr(input, previous);
        put(input, timedOut);
        return step(NOMINATE, slot, input, {v}, [&]() {
            return mScp->getSlot(slot, true)->nominate(wrapValue(v), previous, timedOut);
        });
    }

    bool bump(uint64 slot, Value const& v, bool force)
    {
        std::string input;
        putXdr(input, v);
        put(input, force);
        return step(BUMP, slot, input, {v}, [&]() { return mScp->getSlot(slot, true)->bumpState(v, force); });
    }

    void restore(uint64 slot, SCPEnvelopeWrapperPtr e)
    {
        noteSetOf(e->getStatement());
        std::string input;
        putXdr(input, e->getEnvelope());
        auto values = Slot::getStatementValues(e->getStatement());
        step(RESTORE, slot, input, {values.begin(), values.end()}, [&]() {
            mScp->setStateFromEnvelope(slot, e);
            return true;
        });
    }

    void stopNomination(uint64 slot)
    {
        step(STOP_NOMINATION, slot, "", {}, [&]() {
            mScp->stopNomination(slot);
            return true;
        });
    }

    void runOut(uint64 slot, int timer, std::function<void()> const& act)
    {
        std::string input;
        put(input, uint32_t(timer == Slot::NOMINATION_TIMER ? 0 : 1));
        step(RUN_OUT, slot, input, {}, [&]() {
            act();
            return true;
        });
    }

    // the state after a step

    // whole states take much room, so a hash stands for them unless SCP_FULL is set
    static std::string digest(std::string const& state)
    {
        static bool const full = getenv("SCP_FULL") != nullptr;
        if (full)
        {
            return state;
        }
        auto hash = sha256(state);
        return std::string(hash.begin(), hash.end());
    }

    static void putBallot(std::string& out, BallotProtocol::SCPBallotWrapperUPtr const& b)
    {
        put(out, b != nullptr);
        if (b)
        {
            putXdr(out, b->getBallot());
        }
    }
    static void putValues(std::string& out, ValueWrapperPtrSet const& values)
    {
        put(out, uint32_t(values.size()));
        for (auto const& v : values)
        {
            putXdr(out, v->getValue());
        }
    }
    static void putWrapped(std::string& out, SCPEnvelopeWrapperPtr const& e)
    {
        put(out, e != nullptr);
        if (e)
        {
            putXdr(out, e->getEnvelope());
        }
    }
    static void putEnvelopes(std::string& out, std::map<NodeID, SCPEnvelopeWrapperPtr> const& all)
    {
        put(out, uint32_t(all.size()));
        for (auto const& e : all)
        {
            putXdr(out, e.second->getEnvelope());
        }
    }
    static void putEnvelopes(std::string& out, std::vector<SCPEnvelope> const& all)
    {
        put(out, uint32_t(all.size()));
        for (auto const& e : all)
        {
            putXdr(out, e);
        }
    }

    std::string state(uint64 index)
    {
        std::string out;
        auto slot = mScp->getSlot(index, false);
        if (!slot)
        {
            return out;
        }
        put(out, slot->mFullyValidated);
        put(out, slot->mGotVBlocking);
        auto const& n = slot->mNominationProtocol;
        put(out, n.mNominationStarted);
        put(out, uint32_t(n.mRoundNumber));
        put(out, uint32_t(n.mTimerExpCount));
        put(out, uint32_t(n.mRoundLeaders.size()));
        for (auto const& leader : n.mRoundLeaders)
        {
            putXdr(out, leader);
        }
        putValues(out, n.mVotes);
        putValues(out, n.mAccepted);
        putValues(out, n.mCandidates);
        put(out, n.mLatestCompositeCandidate != nullptr);
        if (n.mLatestCompositeCandidate)
        {
            putXdr(out, n.mLatestCompositeCandidate->getValue());
        }
        putEnvelopes(out, n.mLatestNominations);
        putWrapped(out, n.mLastEnvelope);
        putXdr(out, n.mPreviousValue);
        auto const& b = slot->mBallotProtocol;
        put(out, uint32_t(b.mPhase));
        putBallot(out, b.mCurrentBallot);
        putBallot(out, b.mPrepared);
        putBallot(out, b.mPreparedPrime);
        putBallot(out, b.mCommit);
        putBallot(out, b.mHighBallot);
        put(out, b.mValueOverride != nullptr);
        if (b.mValueOverride)
        {
            putXdr(out, b.mValueOverride->getValue());
        }
        putEnvelopes(out, b.mLatestEnvelopes);
        put(out, b.mHeardFromQuorum);
        put(out, uint32_t(b.mTimerExpCount));
        put(out, uint32_t(b.mCurrentMessageLevel));
        putWrapped(out, b.mLastEnvelope);
        putWrapped(out, b.mLastEnvelopeEmit);
        put(out, b.mLastEnvelope != b.mLastEnvelopeEmit);

        putEnvelopes(out, slot->getLatestMessagesSend());
        putEnvelopes(out, slot->getExternalizingState());
        std::vector<SCPEnvelope> shown;
        slot->processCurrentState(
            [&](SCPEnvelope const& e) {
                shown.push_back(e);
                return true;
            },
            false);
        putEnvelopes(out, shown);
        put(out, uint32_t(mNodes.size()));
        for (auto const& node : mNodes)
        {
            putXdr(out, node);
            put(out, uint32_t(slot->getState(node, false)));
            put(out, uint32_t(slot->getState(node, true)));
        }
        return out;
    }

    // the driver, passed on

    std::string& answer(uint32_t kind)
    {
        mAnswerCount++;
        put(mAnswers, kind);
        return mAnswers;
    }
    std::string& event(uint32_t kind)
    {
        put(mEffects, uint32_t(3));
        put(mEffects, kind);
        return mEffects;
    }

    void signEnvelope(SCPEnvelope& e) override { mInner.signEnvelope(e); }
    SCPEnvelopeWrapperPtr wrapEnvelope(SCPEnvelope const& e) override { return mInner.wrapEnvelope(e); }
    ValueWrapperPtr wrapValue(Value const& v) override { return mInner.wrapValue(v); }
    SCPQuorumSetPtr getQSet(Hash const& h) override { return mInner.getQSet(h); }
    std::optional<std::chrono::milliseconds> getTxSetDownloadWaitTime(Value const& v) const override
    {
        return mInner.getTxSetDownloadWaitTime(v);
    }
    std::chrono::milliseconds getTxSetDownloadTimeout() const override { return mInner.getTxSetDownloadTimeout(); }
    bool isEnvelopeReady(SCPEnvelope const& e) const override { return mInner.isEnvelopeReady(e); }
    ValidationLevel validateValue(uint64 s, Value const& v, bool n) const override { return mInner.validateValue(s, v, n); }
    ValueWrapperPtr extractValidValue(uint64 s, Value const& v) override { return mInner.extractValidValue(s, v); }
    Value makeEmptyTxSetValueFromValue(Value const& v) const override { return mInner.makeEmptyTxSetValueFromValue(v); }
    bool isEmptyTxSetValue(Value const& v) const override { return mInner.isEmptyTxSetValue(v); }
    bool isParallelTxSetDownloadEnabled() const override { return mInner.isParallelTxSetDownloadEnabled(); }
    bool protocolAllowsEmptyTxSetValues() const override { return mInner.protocolAllowsEmptyTxSetValues(); }
    Hash getHashOf(std::vector<xdr::opaque_vec<>> const& v) const override { return mInner.getHashOf(v); }
    bool hasUpgrades(Value const& v) override { return mInner.hasUpgrades(v); }
    ValueWrapperPtr stripAllUpgrades(Value const& v) override { return mInner.stripAllUpgrades(v); }

    uint64 computeHashNode(uint64 s, Value const& prev, bool priority, int32_t round, NodeID const& node) override
    {
        auto res = mInner.computeHashNode(s, prev, priority, round, node);
        auto& out = answer(1);
        put(out, priority);
        put(out, uint32_t(round));
        putXdr(out, node);
        put(out, uint64_t(res));
        return res;
    }
    uint64 computeValueHash(uint64 s, Value const& prev, int32_t round, Value const& v) override
    {
        auto res = mInner.computeValueHash(s, prev, round, v);
        auto& out = answer(2);
        put(out, uint32_t(round));
        putXdr(out, v);
        put(out, uint64_t(res));
        return res;
    }
    uint64 getNodeWeight(NodeID const& node, SCPQuorumSet const& set, bool own) const override
    {
        auto res = mInner.getNodeWeight(node, set, own);
        auto& out = const_cast<Recorder*>(this)->answer(3);
        putXdr(out, node);
        put(out, own);
        put(out, uint64_t(res));
        return res;
    }
    std::chrono::milliseconds computeTimeout(uint32 round, bool nomination) override
    {
        auto res = mInner.computeTimeout(round, nomination);
        auto& out = answer(4);
        put(out, uint32_t(round));
        put(out, uint32_t(nomination ? 0 : 1));
        put(out, uint64_t(res.count()));
        return res;
    }
    ValueWrapperPtr combineCandidates(uint64 s, ValueWrapperPtrSet const& candidates) override
    {
        auto res = mInner.combineCandidates(s, candidates);
        auto& out = answer(5);
        putValues(out, candidates);
        putXdr(out, res->getValue());
        std::set<Value> more{res->getValue()};
        noteValues(s, more);
        return res;
    }
    uint32_t getUpgradeNominationTimeoutLimit() const override
    {
        auto res = mInner.getUpgradeNominationTimeoutLimit();
        put(const_cast<Recorder*>(this)->answer(6), res);
        return res;
    }

    void emitEnvelope(SCPEnvelope const& e) override
    {
        put(mEffects, uint32_t(1));
        putXdr(mEffects, e);
        mInner.emitEnvelope(e);
    }
    void putTimer(int timer, bool set, uint64_t after)
    {
        put(mEffects, uint32_t(2));
        put(mEffects, uint32_t(timer == Slot::NOMINATION_TIMER ? 0 : 1));
        put(mEffects, set);
        put(mEffects, after);
    }
    void setupTimer(uint64 slot, int timer, std::chrono::milliseconds after, std::function<void()> cb) override
    {
        putTimer(timer, cb != nullptr, cb ? after.count() : 0);
        std::function<void()> wrapped;
        if (cb)
        {
            wrapped = [this, slot, timer, cb]() { runOut(slot, timer, cb); };
        }
        mInner.setupTimer(slot, timer, after, wrapped);
    }
    void stopTimer(uint64 slot, int timer) override
    {
        putTimer(timer, false, 0);
        mInner.stopTimer(slot, timer);
    }
    void nominatingValue(uint64 s, Value const& v) override
    {
        putXdr(event(1), v);
        mInner.nominatingValue(s, v);
    }
    void updatedCandidateValue(uint64 s, Value const& v) override
    {
        putXdr(event(2), v);
        mInner.updatedCandidateValue(s, v);
    }
    void startedBallotProtocol(uint64 s, SCPBallot const& b) override
    {
        putXdr(event(3), b);
        mInner.startedBallotProtocol(s, b);
    }
    void acceptedBallotPrepared(uint64 s, SCPBallot const& b) override
    {
        putXdr(event(4), b);
        mInner.acceptedBallotPrepared(s, b);
    }
    void confirmedBallotPrepared(uint64 s, SCPBallot const& b) override
    {
        putXdr(event(5), b);
        mInner.confirmedBallotPrepared(s, b);
    }
    void acceptedCommit(uint64 s, SCPBallot const& b) override
    {
        putXdr(event(6), b);
        mInner.acceptedCommit(s, b);
    }
    void ballotDidHearFromQuorum(uint64 s, SCPBallot const& b) override
    {
        putXdr(event(7), b);
        mInner.ballotDidHearFromQuorum(s, b);
    }
    void recordBallotBlockedOnTxSet(uint64 s, Value const& v) override
    {
        putXdr(event(8), v);
        mInner.recordBallotBlockedOnTxSet(s, v);
    }
    void noteEmptyTxSetValueReplaced(uint64 s) override
    {
        event(9);
        mInner.noteEmptyTxSetValueReplaced(s);
    }
    void valueExternalized(uint64 s, Value const& v) override
    {
        putXdr(event(10), v);
        mInner.valueExternalized(s, v);
    }
};
}
