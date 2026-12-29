# Hex

[![Latest release](https://img.shields.io/github/v/release/tanisperez/hex)](https://github.com/tanisperez/hex/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/tanisperez/hex/build.yml?branch=main)](https://github.com/tanisperez/hex/actions/workflows/build.yml)
[![License](https://img.shields.io/github/license/tanisperez/hex)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Windows-blue)

Hex is a light, native hex editor for Linux and Windows, written in Rust. It shows and changes the
bytes of any file, of any size, and reads them in 20 encodings, EBCDIC among them. No accounts, no
telemetry.

[Website](https://hex.tanis.codes) · [Documentation](https://hex.tanis.codes/docs/) ·
[Download](https://hex.tanis.codes/install.html)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/hero-dark.webp">
  <img alt="The Hex window with a mainframe file read as EBCDIC 1145: the bytes, their text, and the inspector with the values at the cursor." src="site/img/hero-light.webp">
</picture>

- **Any size**: a file of many gigabytes opens at once. Only what is on screen is read.
- **Edit**: overwrite or insert, in the bytes or in the text, with undo. Nothing changes in the file until
  it is saved, and the first save leaves a copy of the original.
- **Encodings**: ASCII, UTF-8, UTF-16, Windows, ISO 8859 and DOS pages, and eight of EBCDIC. A file
  that looks like EBCDIC is noticed.
- **Records**: files without line breaks, one record under another, as a mainframe shows them.
- **Inspector**: the integers, floats, dates, COMP-3 and zoned numbers at the cursor. Writing another value
  writes its bytes.
- **Find and replace**: a text in the encoding of the file, some bytes, or a number.
- **Copy** as hexadecimal, text, Base64, or an array of C or Rust.
- **Information**: CRC-32, MD5, SHA-1, SHA-256, entropy and how often each byte appears.
- Graphite, Blue Moon and Indigo, light and dark. English, Spanish, Galician and Italian.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/records-dark.webp">
  <img alt="The same file as records of 80 bytes, with the two digits of each byte under its character" src="site/img/records-light.webp">
</picture>

## Install

**Linux** (x86_64), on any distribution, for the current user:

```sh
curl -fsSL https://hex.tanis.codes/install.sh | bash
```

**Windows** 10 and 11: the installer or the portable zip of the
[latest release](https://github.com/tanisperez/hex/releases/latest). The installer needs no
administrator.

## Building from source

It needs the stable version of Rust and, on Linux, the development packages of
fontconfig, freetype, Wayland, xkbcommon, X11 and Vulkan (the list is in
`.github/workflows/build.yml`).

```
make run ARGS=data.bin
make install   # optimized build, installed under ~/.local
```

`hex --help` lists the command line.

## Documentation

- [User documentation](https://hex.tanis.codes/docs/)
- [Architecture](docs/architecture.md)
- [Design system](docs/design-system.md)
- [Translations](docs/i18n.md)
- [Releasing](docs/releasing.md)

## Built with

[Rust](https://www.rust-lang.org), [gpui-kit](https://crates.io/crates/gpui-kit) and
[telaio](https://github.com/tanisperez/telaio), the design system shared with its sibling apps.

## License

[Apache 2.0](LICENSE). The licenses of what it includes are in [NOTICE](NOTICE).
