# Port Tracker

Port Tracker grabs copies of the ports you follow on GitHub and keeps them up to date by itself. Add a repository by
its `owner/repo` name, and Port Tracker downloads it into a folder of your choice, then checks it every few minutes and
brings your copy up to date whenever there are new commits. It only downloads: nothing is ever built or run.

<p align="center">
  <img src="docs/screenshot-radar.png" alt="Port Tracker's radar main screen" width="300">
  <img src="docs/screenshot-feed.png" alt="The live feed main screen in the NEON color scheme" width="300">
</p>

## Get it

1. Download `PortTracker.exe` from the [latest release](https://github.com/Hailey-Ross/PortTracker/releases/latest).
2. Run it. Windows may say it protected your PC, because the program is not signed: click **More info**, then
   **Run anyway**.
3. Port Tracker installs itself (into `%LOCALAPPDATA%\PortTracker`, with a Start menu entry) and starts.

It needs Windows 10 or 11 and [Git for Windows](https://git-scm.com/download/win).

## Use it

- **First start:** choose the folder where the copies go. You can change it later in Settings; copies already
  downloaded stay where they are.
- **Add a repository:** click **+ Follow**, type `owner/repo` (or paste its GitHub link) and press Enter. It is
  copied right away and followed from then on.
- **Sign in to GitHub** for faster, more reliable checks: run `gh auth login` once with the
  [GitHub CLI](https://cli.github.com/), or paste a personal access token in Settings (the steps are shown there).
- **Check now** starts a pass right away. The **Activity** tab shows what the passes found, and the
  **Repositories** tab lists everything you follow, with a filter.
- **Per repository** (click it, or right-click): open it on its host, open the folder, pause it, follow another
  branch, highlight commits that touch certain paths, or stop following it (and optionally delete the copy).
- **Renamed or moved repositories** are followed under their new owner and name, with their history kept. The
  copy's folder stays where it is.
- **Ports that moved off GitHub:** when a GitHub repository is only a mirror of another Git host (its description,
  homepage or README points there, and that host has the same history), Port Tracker follows the real host instead.
  If a followed repository disappears from GitHub, it looks for the real host by itself; if the real host goes away
  later, it falls back to the GitHub mirror. **Find the real host** in a repository's menu checks once by hand.

<p align="center">
  <img src="docs/screenshot-repositories.png" alt="The Repositories tab" width="300">
</p>

## The window

Port Tracker has its own rounded, borderless window. Drag it by the title area, double-click the title area to
maximize or restore it, and resize it from any edge. The buttons at the top right switch to the next color scheme
(the round one), keep the window above other windows (the pin), open Settings, minimize and close. Lines that are cut short show their full text when you hover over
them. Times use the 12-hour clock.

Starting Port Tracker again while it runs brings its window to the front instead of opening a second one.

## Settings

<p align="center">
  <img src="docs/screenshot-settings.png" alt="Settings: Display and Behavior" width="300">
  <img src="docs/screenshot-ghost.png" alt="The radar main screen in the GHOST color scheme" width="300">
</p>

- **Display:** pick the main screen, **Radar** (the default) or **Live feed**, and one of five color schemes:
  **NERV** (orange, the default), **SIBYL** (blue), **GHOST** (green), **AKIRA** (red) and **NEON** (pink). The round
  button at the top of the window cycles through them too.
- **Behavior:** how often to check (5 to 60 minutes, 10 by default), starting with Windows, notifications for new
  commits and new ports, and what closing the window does (ask, keep running in the tray, or stop).
- **Reduce motion:** stops the sweeping radar, the scan lines, the breathing orb and the blinking lights. It is the
  one switch for motion. With motion off, or while the window is hidden, Port Tracker redraws about once a second,
  which keeps it light on the CPU. Long lists only lay out the rows near the view.

## New ports

Port Tracker can tell you when [vi.hails.app](https://vi.hails.app) finds a new port of a game you care about. It
is off until you watch a game.

- **Watch games** in Settings, under New ports: search the site's catalog by name and click **Watch**, or click
  **Watch** next to **VI** (ports on vi.hails.app). Ports the site already knows about stay quiet; only ports found
  after you start watching a game are shown.
- **New ports** get a tab of their own, and a notification if notifications are on in Settings. Click **Follow** to
  add one to your repositories (it is copied like any repository you add), or **Dismiss** to take it off the list.
  Nothing is downloaded until you click Follow.
- **How often:** every 30 minutes by default, from 10 minutes up to 6 hours. Each check asks the site once per
  picked game.
- **Site key (optional):** without a key the site answers 15 requests per 12 minutes from your connection and none
  through a VPN. **Get a free key** in Settings raises that to 50 and works from anywhere; the key is shown in full
  once, then kept only in Port Tracker's settings file. You can also paste a key you already have.

## Updates

Port Tracker checks for new versions and offers to install them. Settings has two channels: **Stable** (releases)
and **Dev** (the newest build, possibly rough).

## A separate copy

`PortTracker.exe --dir <folder>` runs a separate Port Tracker that keeps its settings, list and log in that folder
instead of `%LOCALAPPDATA%\PortTracker`. It skips the installer and runs beside your usual one.

## License

[MIT](LICENSE)

The bundled fonts in `assets/fonts` are under the SIL Open Font License 1.1, each with its license text next to it:
Oswald ([OFL-Oswald.txt](assets/fonts/OFL-Oswald.txt)), Barlow Condensed
([OFL-BarlowCondensed.txt](assets/fonts/OFL-BarlowCondensed.txt)), Share Tech Mono
([OFL-ShareTechMono.txt](assets/fonts/OFL-ShareTechMono.txt)) and a subset of Noto Sans JP
([OFL-NotoSansJP.txt](assets/fonts/OFL-NotoSansJP.txt)).
