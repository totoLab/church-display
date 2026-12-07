# Getting a phone to reach the laptop

The remote is the same web app at `http://<PC LAN IP>:<port>/#/remote` (the operator window shows the URL and a QR code).
A touch-screen browser gets the remote even without `#/remote` (`src/main.js`); `#/operator` forces the desktop view.

Symptom "the phone shows the desktop screen cut to size": the page loaded the operator view. Before the touch
default this happened whenever the `#/remote` fragment was missing from the address.

- **Dev (`npm run tauri dev`)**: open port **1420** (Vite). Vite proxies `/api` and `/ws` to the Rust core on 7778 server-side,
  so the phone only needs 1420.
- **Release build**: the core serves the UI itself on **7777**.

## Checklist when the phone can't connect

1. **Is the app up?** `ss -ltn | grep -E ':(1420|7777|7778)'`. During a Rust rebuild the dev core (7778) is down and the remote's
   WebSocket fails even though the Vite page loads.
2. **Firewall (firewalld on this laptop).** The Wi-Fi interface is in the `public` zone, which drops unlisted ports.
   ```
   sudo firewall-cmd --permanent --add-port=1420/tcp --add-port=7777/tcp
   sudo firewall-cmd --reload
   ```
   Without `--permanent` the rule is lost on reload/reboot (that happened once). Check with
   `firewall-cmd --zone=public --list-ports` and `--permanent --list-ports`.
3. **Does the packet arrive at all?** Watch for connections while trying from the phone:
   `ss -tn state established '( sport = :1420 )'`. Nothing at all → the network drops it before the laptop:
   phone on mobile data or a guest network, or the router's **AP/client isolation**.
4. **Workaround that bypasses the LAN:** if both devices are on Tailscale, use the laptop's Tailscale IP
   (`http://100.x.y.z:1420/#/remote`). Tailscale must be running on the phone.

## Phone counter

Clients announce themselves: the remote connects to `/ws?role=remote`; the core counts those and broadcasts `phones`
in the live state ("N telefoni connessi" in the operator header).
