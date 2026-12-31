import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  isUpdateAvailablePhase,
  shouldAutoShowModal,
  type UpdatePhase,
  type UpdaterSnapshot
} from './updater-helpers';

export type { UpdatePhase, UpdaterSnapshot };

export const updater = $state<{
  currentVersion: string;
  autoUpdate: boolean;
  phase: UpdatePhase;
  version: string | null;
  notes: string;
  progress: number;
  error: string | null;
  checkedAt: number | null;
  dismissedVersion: string | null;
  popupOpen: boolean;
  available: boolean;
  installing: boolean;
}>({
  currentVersion: '',
  autoUpdate: true,
  phase: 'idle',
  version: null,
  notes: '',
  progress: 0,
  error: null,
  checkedAt: null,
  dismissedVersion: null,
  popupOpen: false,
  available: false,
  installing: false
});

function applySnapshot(snap: UpdaterSnapshot) {
  updater.currentVersion = snap.currentVersion;
  updater.autoUpdate = snap.autoUpdate;
  updater.phase = snap.phase;
  updater.version = snap.version;
  updater.notes = snap.notes;
  updater.progress = snap.progress;
  updater.error = snap.error;
  updater.checkedAt = snap.checkedAt;
  updater.dismissedVersion = snap.dismissedVersion;
  updater.available = isUpdateAvailablePhase(snap.phase);
  updater.installing = snap.phase === 'installing';
}

export function initUpdater(): () => void {
  let active = true;
  let unlisten: (() => void) | null = null;

  invoke<UpdaterSnapshot>('get_updater_state')
    .then((snap) => {
      if (!active) return;
      applySnapshot(snap);
      void maybeAutoShow();
    })
    .catch(() => {
      // Fuera de Tauri (preview en navegador): se ignora.
    });

  listen<UpdaterSnapshot>('updater-state', ({ payload }) => {
    if (!active) return;
    applySnapshot(payload);
    void maybeAutoShow();
  })
    .then((fn) => {
      if (!active) fn();
      else unlisten = fn;
    })
    .catch(() => {});

  return () => {
    active = false;
    if (unlisten) unlisten();
  };
}

export async function maybeAutoShow() {
  if (!shouldAutoShowModal(updater, updater.popupOpen)) return;
  try {
    if (await getCurrentWindow().isVisible()) {
      updater.popupOpen = true;
      const snap = await invoke<UpdaterSnapshot>('dismiss_update_prompt');
      applySnapshot(snap);
    }
  } catch {
    // preview navegador
  }
}

export function openUpdatePopup() {
  if (updater.version && (updater.available || updater.phase === 'error')) {
    updater.popupOpen = true;
  }
}

export function closeUpdatePopup() {
  if (updater.phase === 'installing') return;
  updater.popupOpen = false;
}

export async function checkForUpdate(manual = true) {
  try {
    const snap = await invoke<UpdaterSnapshot>('check_for_update', { manual });
    applySnapshot(snap);
    if (manual && snap.version && (snap.phase === 'ready' || snap.phase === 'available')) {
      updater.popupOpen = true;
    }
  } catch (e) {
    console.error('update check', e);
  }
}

export async function setAutoUpdate(enabled: boolean) {
  const prev = updater.autoUpdate;
  updater.autoUpdate = enabled;
  try {
    const snap = await invoke<UpdaterSnapshot>('set_auto_update', { enabled });
    applySnapshot(snap);
  } catch (e) {
    console.error('set_auto_update', e);
    updater.autoUpdate = prev;
  }
}

export async function installUpdate() {
  if (updater.phase === 'installing') return;
  try {
    const snap = await invoke<UpdaterSnapshot>('install_update');
    applySnapshot(snap);
  } catch (e) {
    console.error('install update', e);
  }
}

export async function cancelDeferredInstall() {
  try {
    const snap = await invoke<UpdaterSnapshot>('cancel_deferred_install');
    applySnapshot(snap);
  } catch (e) {
    console.error('cancel_deferred_install', e);
  }
}
