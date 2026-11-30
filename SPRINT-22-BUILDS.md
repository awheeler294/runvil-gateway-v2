# Sprint 22 builds (2026-11-30): the installer

The plan is PLAN-SWAP-INSTALLER.md ("Sprint 22 additions", "Done: 22.1",
"Done: 22.2"). Newest last.
- **22.1, the swap installer (switching any time): switch either way, any time, and always see which Gateway is in use.**
  Putting the new Gateway in also keeps `Switch-Runvil-Gateway.exe` in the Runvil folder, so you can switch back and forth later without the downloaded file; every box starts with "In use now: …".
- **22.2, the swap installer (the one file): one file to try and to send.**
  `cargo xtask swap-installer` makes `target\swap\Swap-In-New-Gateway.exe` (about 21.7 MB, the new Gateway inside) with its checksum beside it, in `Swap-In-New-Gateway.exe.sha256`.

The file made on 2026-11-30 at 9:27 AM, from commit 7c2b293: SHA-256
`66e5fdd1ddd77e8bf381879ce118f8ebe74bf2e3993a436ab43b2ecfbf638fab`. It is
made again after sprint 23, so that it holds that work too.

## How to try it yourself

1. Right-click the Runvil icon by the clock and choose Quit; close Workshop.
2. In File Explorer, open
   `C:\Users\cleanroom\Documents\gateway-v2\target\swap` and double-click
   `Swap-In-New-Gateway.exe`.
3. The first box starts with "In use now: …". If you used
   SWAP-IN-NEW-GATEWAY.cmd before, it may say an earlier build of the new
   Gateway is in use: choose Yes to update it to this build. Otherwise
   choose Yes to put the new Gateway in.
4. It offers to copy your `.runvil` folder first (without models): Yes is
   the safe choice.
5. The "Done" box says where `Switch-Runvil-Gateway.exe` is (usually
   `%LOCALAPPDATA%\Runvil`). Start Workshop; it starts the new Gateway by
   itself.
6. To switch back: quit the tray icon and Workshop again, double-click
   `Switch-Runvil-Gateway.exe` in that folder; it says the new Gateway is in
   use; choose Yes to switch back. Start Workshop.
7. To switch to the new Gateway again: the same, with the same
   `Switch-Runvil-Gateway.exe`. Each box tells you which one is in use.

If the Gateway or Workshop is still running, it says so and waits for you
to click Retry; it never closes anything itself. After a Runvil update,
Workshop's own Gateway is back: open `Switch-Runvil-Gateway.exe` to switch
again.

## How to send it to Vinnie (or anyone with Runvil)

1. Send `Swap-In-New-Gateway.exe` from `target\swap` by a file link (Google
   Drive, Slack or Teams); at 21.7 MB it may be too big for email. Paste the
   SHA-256 line above in the same message.
2. Tell them, in short:
   - Quit Runvil from the tray icon and close Workshop, then double-click
     the file.
   - Windows may say "Windows protected your PC" because the file isn't
     signed: click "More info", then "Run anyway".
   - Every box says which Gateway is in use now. Afterwards,
     `Switch-Runvil-Gateway.exe` in the Runvil folder switches back and
     forth any time; the downloaded file can be deleted.
   - A Runvil update puts Workshop's own Gateway back; open the switcher to
     switch again.
   - To check the file (optional): in PowerShell,
     `Get-FileHash .\Swap-In-New-Gateway.exe` must show the same SHA-256.
3. Runvil installed for all users (under Program Files) isn't handled yet:
   it says so and changes nothing.
