# How it works

Why the app is careful with the keyboard, and the serial protocol it speaks. The protocol was reverse engineered by
bvlthvzvr in [HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT); this repository ports that work and is
tested against vectors produced by it.

## How the keyboard behaves, and what this app does about it

Two properties of the HM80 protocol explain most of the trouble with the stock software:

1. **The keyboard compares the firmware version in the host's hello with its own.** On a mismatch it demands a
   firmware image, stops typing and replugs itself every ten seconds until it gets one.
2. **The keyboard never reports its per-key settings.** The host sends a CRC-32 per layer, and the keyboard
   downloads every layer that differs. Whatever profile the host holds overwrites the keyboard.

So the app is built around not doing either by accident:

- Connecting only **listens**. In that mode `Host` parses packets and can not produce a reply.
- **Syncing** is an explicit step. It needs three consistent heartbeats from model `m14a` and a profile you chose.
  The app asks once, when pairing (with an extra tick for an unverified firmware), and then only syncs while the
  profile and firmware match what you confirmed.
- The hello always echoes the version the keyboard itself reported, pinned when syncing starts. If a later
  heartbeat reports another version or model, the app goes silent for that connection instead of echoing it.
- Firmware requests (`0x14` / `0x15`) are never answered, and seeing one stops all replies.
- The app has no factory profile at all.

## Protocol summary

CDC-ACM serial, 32-byte packets: `[cmd][30 bytes][sum of bytes 0..30 & 0xFF]`.

| cmd | direction | meaning |
| --- | --- | --- |
| `0x01` | kb → host | heartbeat, ~33 Hz: model, firmware version, live travel of the key that moved last |
| `0x01` | host → kb | hello: firmware version (3 bytes), CRC-32 of each of the 6 layers |
| `0x14`, `0x15` | kb → host | firmware image / chunk request |
| `0x16` | both | per-layer lighting struct (5 bytes) |
| `0x17` | both | global settings block (21 bytes) |
| `0x18` | kb → host, reply | pull one 18-byte per-key record |
| `0x19` | kb → host | calibration table, 5 keys a packet; `0xFE` in byte 7: one key just measured |
| `0x19` | host → kb | `19 01` start calibration, `19 00` stop and save; `19 02` (factory reset) is never sent |
| `0x1D` | host → kb | screen upload: `1D 02 <u32 size>` start, `1D 03 <name> <u32 length>` file header, `1D 04 <u32 offset> <u8 n> <data>` chunk (n ≤ 24), `1D 07` end, `1D 06` cancel |
| `0x1D` | kb → host | screen upload: `1D 01` ready, `1D 03 <u32 offset> <u8 n>` chunk request, `1D 05` file done |
