// React glue for the unified unsaved-draft guard: panels register their draft,
// the shell asks pending guards before it leaves a page or switches a tab.
import { createContext, useContext, useEffect, useRef } from 'react';
import type { DraftGuard, DraftHub, SaveResult } from './draft';

export const DraftContext = createContext<DraftHub | null>(null);
export const LeaveContext = createContext<(proceed: () => void) => void>(proceed => proceed());

export function useLeave() {
    return useContext(LeaveContext);
}

export function useDraftGuard(label: string, dirty: boolean | (() => boolean), save: () => Promise<SaveResult>) {
    const hub = useContext(DraftContext);
    const latest = useRef<DraftGuard>({label, dirty, save});
    latest.current = {label, dirty, save};
    useEffect(() => {
        if (!hub) return;
        return hub.register({
            get label() { return latest.current.label; },
            get dirty() { return latest.current.dirty; },
            save: () => latest.current.save(),
        });
    }, [hub]);
}
