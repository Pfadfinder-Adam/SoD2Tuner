# SoD2 Tuner

Tool for State of Decay 2 (Steam, Windows). Two parts:

1. **Multipliers (mod):** sliders for game values (stack size, backpack and trunk slots, weapon durability, zoom, vehicles, zones, base limits, item weight). The tuner writes one mod pak: `%LOCALAPPDATA%\StateOfDecay2\Saved\Paks\900-SoD2Tuner_P.pak`. The game's own files are never changed.
2. **Save editor:** survivors, locker, vehicles, base, community and a world map.

Download: [Nexus Mods](https://www.nexusmods.com/stateofdecay2/mods/1885)

Save editor idea: Community Editor by KaiHeilos (Nexus mod 45). No code from it is used.
Icons and texts are read from the game files on the player's PC. No game files are in this repository.

## Build

Needs [Rust](https://rustup.rs) (stable) on Windows.

```
cd sod2tuner
cargo build --release
```

The exe is `sod2tuner\target\release\sod2tuner.exe`. The Nexus file is built from this code the same way.

Folders:

- `sod2tuner` - the program (egui window).
- `sod2pak` - reads and writes the game's `.pak` and `.uasset` files.
- `sod2save` - reads and writes save files.
- `release` - texts of the download; [CHANGES.md](release/CHANGES.md) lists what is new.

## Experimental: "Base slots" page

This page is **not finished**. It is hidden in the Nexus build.

The idea: move the slots of a base and add your own slots. This needs changes in the game engine. That work is in progress.

If you want to look at it anyway:

```
cd sod2tuner
cargo build --release --features base_slots
```

Use it only on a copy of your saves. It can break your base.

## Support

If the tool helps you, you can buy me a coffee: [ko-fi.com/pfadfinder](https://ko-fi.com/pfadfinder)

## License

PolyForm Noncommercial 1.0.0 with additional terms: free to use, change and share for noncommercial purposes; a version you share
comes with its source code under the same license. The terms are in [LICENSE](LICENSE), explained in [NOTICE](NOTICE).
Versions before 1.0.2 stay under GPL-3.0.
