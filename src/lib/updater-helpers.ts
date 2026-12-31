export type UpdatePhase =
  | 'idle'
  | 'checking'
  | 'upToDate'
  | 'available'
  | 'downloading'
  | 'ready'
  | 'waitingIdle'
  | 'installing'
  | 'error';

export type UpdaterSnapshot = {
  currentVersion: string;
  autoUpdate: boolean;
  phase: UpdatePhase;
  version: string | null;
  notes: string;
  progress: number;
  error: string | null;
  checkedAt: number | null;
  dismissedVersion: string | null;
};

export function isUpdateAvailablePhase(phase: UpdatePhase): boolean {
  return (
    phase === 'available' ||
    phase === 'downloading' ||
    phase === 'ready' ||
    phase === 'waitingIdle' ||
    phase === 'installing'
  );
}

export function shouldAutoShowModal(
  snap: Pick<UpdaterSnapshot, 'phase' | 'version' | 'dismissedVersion'>,
  popupOpen: boolean
): boolean {
  if (popupOpen || !snap.version) return false;
  if (snap.phase !== 'ready' && snap.phase !== 'available') return false;
  return snap.dismissedVersion !== snap.version;
}
