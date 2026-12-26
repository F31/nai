import './v561-voice.css';
import { createRoot } from 'react-dom/client';
import { NightApp } from './night/shell';

export * from './night/core';
export * from './night/panels';
export { NightApp as Voice } from './night/shell';

createRoot(document.getElementById('root')!).render(<NightApp />);
