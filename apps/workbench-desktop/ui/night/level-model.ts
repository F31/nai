// Device aggregate readouts for the live stage.
//
// `v561_live_status` reports device-confirmed sample counts (`samples` /
// `played_samples`, from the authenticated output receipt), but the backend
// has no audio-level aggregate contract. UI01 and the night-studio design
// require drawing levels only from device aggregate values and showing
// "不可用" when absent, so the stage renders no animated placeholder meter
// and no synthetic waveform: the level marker is always the unavailable
// label, and the sample track is driven only by those device receipts.

export const LEVEL_UNAVAILABLE = '设备电平不可用';
export const SAMPLES_UNAVAILABLE = '设备采样未回报';

export type DeviceSamples = {available: boolean; percent: number; text: string};

function parseCount(value: string | number | null | undefined): bigint | null {
    if (value === undefined || value === null) return null;
    if (typeof value === 'string' && value.trim() === '') return null;
    try {
        const count = BigInt(value);
        return count >= 0n ? count : null;
    } catch {
        return null;
    }
}

export function deviceSamples(view: {
    samples?: string | number | null;
    playedSamples?: string | number | null;
}): DeviceSamples {
    const total = parseCount(view.samples);
    const played = parseCount(view.playedSamples);
    if (total === null || played === null || total <= 0n || played > total) {
        return {available: false, percent: 0, text: SAMPLES_UNAVAILABLE};
    }
    return {
        available: true,
        percent: Number((played * 1000n) / total) / 10,
        text: `设备采样 已播 ${played} / ${total}`,
    };
}
