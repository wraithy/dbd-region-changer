# DBD Region Changer

A modern Dead by Daylight region changer for Windows. Pick which AWS GameLift region the game connects to from a clean desktop UI, with live ping per region.

Built with Tauri + React. Single ~15 MB executable, no installer required.

## Screenshot

<img width="822" height="772" alt="image" src="https://github.com/user-attachments/assets/46ea15b8-3528-4449-9009-668a6dd64389" />

## How it works

Dead by Daylight uses AWS GameLift servers. This tool redirects the GameLift hostnames in your Windows hosts file to a chosen region's IP address. Same approach as the [original Python tool by Kinuseka](https://github.com/Kinuseka/DBD-Region-Changer), rewritten in Rust + a proper desktop UI.

- Region list is fetched live from AWS's GameLift documentation
- IPs are resolved over DNS-over-HTTPS (Cloudflare → Quad9 fallback) so local DNS settings don't interfere
- Ping is a TCP connect to `<endpoint>:443` (no ICMP, no admin needed for the probe)
- Applying a region writes entries tagged `# DBD Region Changer by Wraith (wth.gg)` so untagged user entries are never touched

### Heads up: affects all GameLift games

Because the hosts file is system-wide and we override the GameLift hostnames themselves (not DBD's process), **any other AWS GameLift-backed game on your machine will also route to the chosen region while a region is applied**. Click **Revert** to remove the redirect and restore normal routing for all games.

Per-process scoping would require Windows Firewall rules tied to the DBD executable. That's a bigger rewrite and the cross-game caveat applies differently (other games would fail to connect instead of being silently redirected), so for now we match the legacy tool's behaviour and document it.

## Usage

1. Download `DBD Region Changer.exe` from the [latest release](https://github.com/wraithy/dbd-region-changer/releases/latest)
2. Run it (a UAC prompt will appear, admin is required to edit the hosts file)
3. Pick a region and click **Use**
4. Restart Dead by Daylight

Click **Revert** to remove all changes.

## Building from source

Requirements:

- Node.js 22+
- Rust toolchain (`rustup`)
- Windows 10/11

```bash
npm install
npm run tauri build
```

Output: `src-tauri/target/release/DBD Region Changer.exe`

Dev mode (hot reload):

```bash
npm run tauri dev
```

## Releasing a new version

1. Bump version: `npm run bump 0.2.0`
2. Commit and tag: `git commit -am "v0.2.0" && git tag v0.2.0 && git push --tags`
3. Build: `npm run tauri build`
4. Attach `DBD Region Changer.exe` to the GitHub release

## Credits

- Made by [Wraith](https://wth.gg)
- Original tool: [Kinuseka/DBD-Region-Changer](https://github.com/Kinuseka/DBD-Region-Changer)
- Support: [ko-fi.com/wth](https://ko-fi.com/wth)

## License

GPL-3.0
