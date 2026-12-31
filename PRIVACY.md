# Privacy Policy

**Effective date:** December 2026  
**Software:** Dejavu (`https://github.com/whoisstasis/Dejavu`)  
**Maintainer:** whoisstasis

Dejavu is a local-first Windows game clip recorder and editor. It is designed to run entirely on your computer without user accounts, cloud storage, or tracking.

## 1. Data We Do Not Collect

Dejavu does **not** collect, transmit, or sell personal information. Specifically, Dejavu has:

- No user accounts or sign-in
- No telemetry, crash reporting, or analytics
- No advertising identifiers or tracking
- No cloud sync or remote upload of your clips, audio, screenshots, or settings

## 2. Data Stored Locally on Your Computer

All recordings and application data remain on your device:

- **Clips, edited exports, and screenshots:** Saved in `Videos\Dejavu` (or another folder you choose in Settings).
- **Application settings and library metadata:** Saved locally in your Windows AppData directory (`settings.json`, `playlists.json`, `edits.json`, `clipmeta.json`, custom covers, cached thumbnails, extracted editor audio peaks/WAVs, cached game artwork, and rotating diagnostic logs).

You can delete any of these files at any time through the app, Settings › Storage, or Windows File Explorer.

## 3. External Network Requests

Dejavu only makes limited network requests for optional or utility features:

1. **Game detection and artwork (optional, cached):** To identify detected games and display game icons/hero images, Dejavu may query public endpoints from **Discord's detectable games list**, **Steam**, the **Microsoft Store**, and **SteamGridDB** (if configured). Responses are cached locally on disk and are never requested during active capture.
2. **Discord Rich Presence (opt-in, disabled by default):** When enabled in Settings, Dejavu communicates with your locally running Discord desktop client over local IPC to display your current status (for example, the detected game name and whether you are capturing or idle). Once sent to the Discord client, that information is governed by Discord's own Privacy Policy.
3. **Automatic updates:** Dejavu checks GitHub Releases (`https://github.com/whoisstasis/Dejavu/releases/latest/download/latest.json`) to see whether a newer version is available and to download signed updates.

When interacting with any third-party service above, standard network metadata (such as your IP address) may be processed by that service under its own privacy policy.

## 4. Sharing Clips

Dejavu provides drag-and-drop and clipboard copy helpers so you can share files with other apps (such as chat clients). Dejavu does not upload clips to any server itself; any sharing happens solely through the third-party application you choose.

## 5. Changes to This Policy

Updates to this Privacy Policy will be published in this repository with an updated effective date.

## 6. Contact

If you have questions about this Privacy Policy, please open an issue at:  
https://github.com/whoisstasis/Dejavu/issues
