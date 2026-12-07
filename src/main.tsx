import { isTauri } from '@tauri-apps/api/core';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './ui/App';
import './styles.css';

createRoot(document.getElementById('root')!).render(
  isTauri() ? (
    <StrictMode>
      <App />
    </StrictMode>
  ) : (
    <p>
      This is the desktop app's window. Run it with <code>npm run tauri dev</code>.
    </p>
  ),
);
