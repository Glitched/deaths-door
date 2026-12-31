# TODO

- iOS app: switch its night cards to the server's `night_steps[].cards`, and delete its own rules (`Models/NightActions`).
- iOS app: use `/game/vote/voter`, `Idempotency-Key`, and `/game/undo` + `/game/redo`.
- Tablet app: add travelers in setup and during the game.
- Tablet app: sound and lights. Needs the tablet's ALSA and udev libraries in `pad3-os/sysroot`, and the `sound` and `lights` features on.
- Tablet app: try it on the tablet: touch, staying awake, the TV page, and a Wi-Fi hotspot for when there is no router.
