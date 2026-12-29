# Windows packaging

| File | Purpose |
| --- | --- |
| `hex.iss` | Inno Setup installer, for the current user, without administrator rights |
| `console.manifest`, `merge-manifest.ps1` | keep a double click from opening a console window |

`hex.exe` is a console binary, so a terminal waits for `hex --help` and reads its exit code.
`merge-manifest.ps1` runs after the release build and before packaging.

## Opening files

The installer adds Hex to the "Open with" list of Windows, for any file, and never makes itself the
default. "Open with Hex" in the menu of every file is an option that starts unchecked.

## Testing it

On Windows, with Inno Setup 6:

```powershell
cargo build --release
powershell -File packaging\windows\merge-manifest.ps1 target\release\hex.exe
ISCC.exe /DAppVersion=0.1.0 /DSourceExe=%CD%\target\release\hex.exe packaging\windows\hex.iss
```
