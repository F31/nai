// Shared UI cadences: polling intervals, retry delays and safety/receipt timeouts.
// Kept in one place so operator-facing refresh rates stay consistent across pages.
export const TIMING = {
    liveStatus: 200,
    trialStatus: 250,
    bridgeStatus: 400,
    faqStatus: 1000,
    safetyStatus: 1000,
    storyClock: 1000,
    inboxFallback: 3000,
    inboxWatchdog: 4000,
    clockTick: 500,
    toast: 3000,
    voiceRecordLimit: 60000,
    voiceAskLimit: 20000,
    // Mic level meter: the recorder exposes peak-since-last-poll, so the
    // poll interval doubles as the meter's decay window.
    micLevelPoll: 150,
    // Mirror frame polling: the stage asks the stage:// protocol this often.
    stageFramePoll: 120,
    policyRead: 8000,
    policyRetry: 400,
    safetyReceipt: 2500,
    pollMaxBackoff: 8000,
} as const;
