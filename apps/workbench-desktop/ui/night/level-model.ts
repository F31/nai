// Device aggregate readouts for the live stage.
//
// `v561_live_status` reports device-confirmed sample counts (`samples` /
// `played_samples`) and the authenticated output receipt's cumulative PCM
// level (`output_peak_q16` / `output_rms_q16`, measured from frames actually
// submitted to the output device in that device session). UI01 and the
// night-studio design require drawing levels only from device aggregate values
// and showing "不可用" when absent, so the stage renders no animated placeholder
// meter and no synthetic waveform: the level marker reads only those receipt
// values, and the sample track is driven only by the device receipt counts.

export const LEVEL_UNAVAILABLE = '设备电平不可用';
export const SAMPLES_UNAVAILABLE = '设备采样未回报';

export type DeviceSamples = {available: boolean; percent: number; text: string};
export type DeviceLevel = {available: boolean; peakQ16: number; rmsQ16: number; peakPercent: number; text: string};

function parseQ16(value: number | null | undefined): number | null {
    if (typeof value !== 'number' || !Number.isInteger(value) || value < 0 || value > 65535) return null;
    return value;
}

function dbfs(q16: number) {
    return q16 === 0 ? '-∞ dBFS' : (20 * Math.log10(q16 / 65535)).toFixed(1) + ' dBFS';
}

export function deviceLevel(view: {
    outputPeakQ16?: number | null;
    outputRmsQ16?: number | null;
}): DeviceLevel {
    const peak = parseQ16(view.outputPeakQ16);
    const rms = parseQ16(view.outputRmsQ16);
    if (peak === null || rms === null || rms > peak) {
        return {available: false, peakQ16: 0, rmsQ16: 0, peakPercent: 0, text: LEVEL_UNAVAILABLE};
    }
    return {
        available: true,
        peakQ16: peak,
        rmsQ16: rms,
        peakPercent: Math.round((peak * 1000) / 65535) / 10,
        text: `设备电平 峰值 ${dbfs(peak)} · RMS ${dbfs(rms)}`,
    };
}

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
