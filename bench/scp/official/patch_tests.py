"""Puts the recorder into the official tests: patch_tests.py SOURCE TARGET"""
import sys

source, target = sys.argv[1:]
text = open(source).read()

def swap(old, new, times=1):
    global text
    assert text.count(old) == times, (old, text.count(old))
    text = text.replace(old, new)

swap('#include "util/XDROperators.h"\n', '#include "util/XDROperators.h"\n#include "recorder.h"\n')
swap('    SCP mSCP;\n', '    Recorder mRecorder;\n    SCP mSCP;\n')
swap('        : mSCP(*this, nodeID, isValidator, qSetLocal)\n', '        : mRecorder(*this), mSCP(mRecorder, nodeID, isValidator, qSetLocal)\n')
swap('''            std::make_shared<SCPQuorumSet>(mSCP.getLocalQuorumSet());
        storeQuorumSet(localQSet);
''', '''            std::make_shared<SCPQuorumSet>(mSCP.getLocalQuorumSet());
        storeQuorumSet(localQSet);
        mRecorder.start(mSCP, qSetLocal);
''')
swap('return mSCP.getSlot(slotIndex, true)->bumpState(v, true);', 'return mRecorder.bump(slotIndex, v, true);')
swap('return mSCP.getSlot(slotIndex, true)->nominate(wv, value, timedout);', 'return mRecorder.nominate(slotIndex, value, value, timedout);')
swap('''        auto envW = mSCP.getDriver().wrapEnvelope(envelope);
        return mSCP.receiveEnvelope(envW);
''', '''        return mRecorder.receive(envelope);
''')
swap('.mSCP.setStateFromEnvelope(', '.mRecorder.restore(', text.count('.mSCP.setStateFromEnvelope('))
open(target, 'w').write(text)
