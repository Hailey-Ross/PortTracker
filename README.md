# Port Tracker

Port Tracker grabs copies of the ports you follow on GitHub and keeps them up to date by itself. Add a repository by
its `owner/repo` name, and Port Tracker downloads it into a folder of your choice, then checks it every few minutes and
brings your copy up to date whenever there are new commits. It only downloads: nothing is ever built or run.

![Port Tracker](docs/screenshot.png)

## Get it

1. Download `PortTracker.exe` from the [latest release](https://github.com/Hailey-Ross/PortTracker/releases/latest).
2. Run it. Windows may say it protected your PC, because the program is not signed: click **More info**, then
   **Run anyway**.
3. Port Tracker installs itself (into `%LOCALAPPDATA%\PortTracker`, with a Start menu entry) and starts.

It needs Windows 10 or 11 and [Git for Windows](https://git-scm.com/download/win).

## Use it

- **First start:** choose the folder where the copies go. You can change it later in Settings; copies already
  downloaded stay where they are.
- **Add a repository:** type `owner/repo` (or paste its GitHub link) and press Enter. It is copied right away and
  followed from then on.
- **Sign in to GitHub** for faster, more reliable checks: run `gh auth login` once with the
  [GitHub CLI](https://cli.github.com/), or paste a personal access token in Settings (the steps are shown there).
- **Per repository** (click it, or right-click): pause it, follow another branch, highlight commits that touch
  certain paths, or stop following it (and optionally delete the copy).
- **Renamed or moved repositories** are followed under their new owner and name, with their history kept. The
  copy's folder stays where it is.

## Updates

Port Tracker checks for new versions and offers to install them. Settings has two channels: **Stable** (releases)
and **Dev** (the newest build, possibly rough).

## License

[MIT](LICENSE)
