// Unified unsaved-draft registry for the V6.1 night studio.
// Pure logic (no React) so the leave policy can be unit tested without a DOM.
export type SaveResult = {ok: boolean; error?: string};
export type DraftGuard = {
    label: string;
    dirty: boolean | (() => boolean);
    save: () => Promise<SaveResult>;
};

export function isDirty(guard: DraftGuard): boolean {
    return typeof guard.dirty === 'function' ? guard.dirty() : guard.dirty;
}

export function createDraftHub() {
    const entries = new Map<symbol, DraftGuard>();
    return {
        register(guard: DraftGuard): () => void {
            const id = Symbol('draft');
            entries.set(id, guard);
            return () => { entries.delete(id); };
        },
        pending(): DraftGuard[] {
            return [...entries.values()].filter(isDirty);
        },
        size(): number {
            return entries.size;
        },
        clear() {
            entries.clear();
        },
    };
}
export type DraftHub = ReturnType<typeof createDraftHub>;

/**
 * Saves every dirty guard in order. The first failure stops the sequence and
 * keeps the caller on the page (never navigates after a failed save).
 */
export async function savePending(guards: DraftGuard[]): Promise<SaveResult> {
    for (const guard of guards) {
        let result: SaveResult;
        try {
            result = await guard.save();
        } catch {
            return {ok: false, error: `${guard.label}保存失败，尚未离开。`};
        }
        if (!result.ok) {
            return {ok: false, error: result.error || `${guard.label}保存失败，尚未离开。`};
        }
    }
    return {ok: true};
}
