# Changes

## 1.0.2

Save editor
- A new gun has its own empty magazine. Before, it could share one with the gun it was copied from.
- A damaged survivor or locker file is refused and changes nothing. Files made with older versions still work.
- Before a save is written, the tuner checks that every item link in it still leads somewhere. An edit that would break the save is not written.
- A save is written in full or not at all. If the game changed the file in the meantime, the tuner says so and keeps the game's file.
- A new plague heart stands where the game had one before, else on a free place of the map.
- Nobody gets the same trait twice, and an item has at least one piece.

License
- From this version on: PolyForm Noncommercial 1.0.0 with additional terms. See LICENSE and NOTICE.
