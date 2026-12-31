import { describe, expect, it } from 'vitest';
import { isUpdateAvailablePhase, shouldAutoShowModal, type UpdatePhase } from './updater-helpers';

describe('isUpdateAvailablePhase', () => {
  it('returns true for actionable or active update phases', () => {
    const active: UpdatePhase[] = ['available', 'downloading', 'ready', 'waitingIdle', 'installing'];
    for (const phase of active) {
      expect(isUpdateAvailablePhase(phase)).toBe(true);
    }
  });

  it('returns false for idle, checking, upToDate, and error', () => {
    const inactive: UpdatePhase[] = ['idle', 'checking', 'upToDate', 'error'];
    for (const phase of inactive) {
      expect(isUpdateAvailablePhase(phase)).toBe(false);
    }
  });
});

describe('shouldAutoShowModal', () => {
  it('returns true when ready or available for a non-dismissed version', () => {
    expect(
      shouldAutoShowModal({ phase: 'ready', version: '1.33.0', dismissedVersion: null }, false)
    ).toBe(true);
    expect(
      shouldAutoShowModal({ phase: 'available', version: '1.33.0', dismissedVersion: '1.32.2' }, false)
    ).toBe(true);
  });

  it('returns false when already open, missing version, already dismissed, or other phase', () => {
    expect(
      shouldAutoShowModal({ phase: 'ready', version: '1.33.0', dismissedVersion: null }, true)
    ).toBe(false);
    expect(
      shouldAutoShowModal({ phase: 'ready', version: null, dismissedVersion: null }, false)
    ).toBe(false);
    expect(
      shouldAutoShowModal({ phase: 'ready', version: '1.33.0', dismissedVersion: '1.33.0' }, false)
    ).toBe(false);
    expect(
      shouldAutoShowModal({ phase: 'downloading', version: '1.33.0', dismissedVersion: null }, false)
    ).toBe(false);
    expect(
      shouldAutoShowModal({ phase: 'checking', version: '1.33.0', dismissedVersion: null }, false)
    ).toBe(false);
  });
});
