import type { ReactNode } from 'react';

const PATHS: Record<string, string> = {
    live: 'M4 5h16v13H4z M9 21h6 M10 9l5 3-5 3z',
    plan: 'M5 4h14v17H5z M9 3v3 M15 3v3 M9 11h6 M9 15h4',
    spark: 'M10 3Q10 12 2 13Q10 14 10 22Q11 14 19 13Q11 12 10 3Z M19 2v6 M16 5h6',
    memory: 'M4 5Q12 0 20 5v14Q12 24 4 19Z M4 5Q12 10 20 5 M4 12Q12 17 20 12',
    book: 'M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14',
    folder: 'M2 5h8l2 3h10v12H2z M2 11h20',
    chart: 'M4 3v18h17 M9 16v-5 M14 16V5 M19 16V8',
    gear: 'M9 3l1-1h4l1 3 3 1 2-1 2 4-2 2v3l2 2-2 4-3-1-2 1-1 2h-4l-1-3-3-1-2 1-2-4 2-2v-3L2 8l2-4 3 1z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0',
    user: 'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0 M4 21a8 7 0 0 1 16 0',
    model: 'M12 2 2 7l10 5 10-5z M2 12l10 5 10-5 M2 17l10 5 10-5',
    chat: 'M4 4h16q2 0 2 2v11q0 2-2 2H9l-5 3v-3q-2 0-2-2V6q0-2 2-2 M7 10h10 M7 14h6',
    radio: 'M14 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0 M8 7q-5 5 0 10 M16 7q5 5 0 10 M5 4q-8 8 0 16 M19 4q8 8 0 16',
    list: 'M8 6h13 M8 12h13 M8 18h13 M3 6h.5 M3 12h.5 M3 18h.5',
    add: 'M12 5v14 M5 12h14',
    close: 'M6 6l12 12 M6 18 18 6',
    go: 'm9 6 6 6-6 6',
    left: 'M15 5 8 12l7 7',
    right: 'M9 5l7 7-7 7',
    down: 'm6 9 6 6 6-6',
    edit: 'M4 16 17 3l4 4L8 20l-5 1z M14 6l4 4 M13 21h8',
    play: 'M6 4v16l14-8z',
    pause: 'M8 5v14M16 5v14',
    next: 'M5 5v14l11-7zM19 5v14',
    previous: 'M19 5v14L8 12z M5 5v14',
    stop: 'M5 5h14v14H5z',
    mic: 'M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 10v2a7 7 0 0 0 14 0v-2 M12 19v3',
    micOff: 'M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 10v2a7 7 0 0 0 14 0v-2 M12 19v3 M4 4l16 16',
    mute: 'M3 9h4l5-5v16l-5-5H3z M16 9l6 6 M16 15l6-6',
    sound: 'M3 9h4l5-5v16l-5-5H3z M16 8q4 4 0 8 M19 5q6 7 0 14',
    full: 'M3 9V3h6 M15 3h6v6 M21 15v6h-6 M9 21H3v-6',
    send: 'M3 11 21 3l-7 18-3-8z M11 13 21 3',
    ok: 'M4 12l5 5L20 6',
    help: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M9 9a3 3 0 1 1 5 2l-2 2v1 M12 17h.1',
    chip: 'M5 5h14v14H5zM9 9h6v6H9zM9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3',
    tune: 'M3 7h5m4 0h9M3 17h9m4 0h5M8 5h4v4H8zM12 15h4v4h-4z',
    clock: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M12 6v6l4 2',
    bell: 'M5 10a7 7 0 0 1 14 0v5l2 3H3l2-3z M10 21h4',
    link: 'M10 8l3-3a5 5 0 0 1 7 7l-3 3M14 16l-3 3a5 5 0 0 1-7-7l3-3M8 16l8-8',
    up: 'm6 15 6-6 6 6',
    wave: 'M3 10v4 M7 6v12 M11 3v18 M15 7v10 M19 5v14 M23 10v4',
    video: 'M2 5h14v14H2z M16 10l6-4v12l-6-4',
    save: 'M5 3h11l5 5v13H3V3h2m2 0v6h9V3M7 21v-8h10v8',
    vote: 'M4 20v-8h3v8zM10.5 20V4h3v16zM17 20V9h3v11z',
    shuffle: 'M3 6h2q4 0 7 6t7 6h2m-3-3 3 3-3 3M3 18h2q4 0 6.2-3M15 8q2-2 4-2h2m-3-3 3 3-3 3',
    more: 'M5 12h.1M12 12h.1M19 12h.1',
    // Aspect-ratio toggle: the frame shows the CURRENT ratio, the paired
    // arrows signal the switch (icon reflects state, tooltip states the action).
    ratioWide: 'M2 7h20v10H2z M9 10 7 12l2 2 M15 10l2 2-2 2',
    ratioTall: 'M7 2h10v20H7z M10 9l2-2 2 2 M10 15l2 2 2-2',
};

export function Icon({ name }: { name: string }) {
    return <svg viewBox="0 0 24 24" aria-hidden="true"><path d={PATHS[name] ?? ''} /></svg>;
}
export function Emblem() {
    return <svg viewBox="0 0 36 32" style={{ width: 36, height: 32 }} aria-hidden="true"><path d="M3 21V12M10 26V6M17 21V11M24 28V4M31 21V11" /></svg>;
}

export function Card({ title, action, children, className, ariaLabel }: {
    title?: ReactNode; action?: ReactNode; children: ReactNode; className?: string; ariaLabel?: string;
}) {
    return <section className={'card' + (className ? ' ' + className : '')} aria-label={ariaLabel}>
        {(title || action) && <div className="between cardhead"><h2>{title}</h2>{action}</div>}
        {children}
    </section>;
}

export function PageTitle({ title, actions }: { title: ReactNode; actions?: ReactNode }) {
    return <div className="title between">
        <div className="row"><h1>{title}</h1></div>
        {actions && <div className="row wrap">{actions}</div>}
    </div>;
}

export function Tabs<T extends string>({ label, items, value, onChange }: {
    label: string; items: readonly (readonly [T, ReactNode])[]; value: T; onChange: (value: T) => void;
}) {
    return <div className="tabs" role="tablist" aria-label={label}>
        {items.map(([id, text]) => <button key={id} type="button" role="tab"
            aria-selected={id === value} className={id === value ? 'active' : ''}
            onClick={() => onChange(id)}>{text}</button>)}
    </div>;
}

export function Note({ children }: { children: ReactNode }) {
    return <div className="note">{children}</div>;
}

export function Tag({ children, tone }: { children: ReactNode; tone?: string }) {
    return <span className={'tag' + (tone ? ' ' + tone : '')}>{children}</span>;
}

export function Line({ label, children }: { label: ReactNode; children?: ReactNode }) {
    return <div className="between line"><div className="grow">{label}</div>{children}</div>;
}

export function Choice({ title, detail, onClick, action = '配置' }: {
    title: ReactNode; detail: ReactNode; onClick: () => void; action?: string;
}) {
    return <div className="between line">
        <div className="grow"><b>{title}</b><p>{detail}</p></div>
        <button className="link" onClick={onClick}>{action} <Icon name="go" /></button>
    </div>;
}

export function Field({ label, children }: { label: ReactNode; children: ReactNode }) {
    return <label className="field">{label}{children}</label>;
}

export function Modal({ title, children, footer, onClose }: {
    title: string; children: ReactNode; footer?: ReactNode; onClose: () => void;
}) {
    return <div className="modal-layer" onClick={event => { if (event.target === event.currentTarget) onClose(); }}>
        <dialog open aria-label={title} onCancel={event => { event.preventDefault(); onClose(); }}>
            <button type="button" className="plain modal-close" aria-label="关闭" onClick={onClose}><Icon name="close" /></button>
            <h2>{title}</h2>
            <div className="col" style={{ gap: 4 }}>{children}</div>
            {footer && <div className="modal-foot">{footer}</div>}
        </dialog>
    </div>;
}
