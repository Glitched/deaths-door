# TODO

- Some Trouble Brewing ability text differs from the published tokens, most notably the Butler ("You cannot be drunk or poisoned") and the Baron ("You have no ability").
- iOS app: switch its night cards to the server's `night_steps[].cards`, and delete its own rules (`Models/NightActions`).
- iOS app: use `/game/vote/voter`, `Idempotency-Key`, and `/game/undo` + `/game/redo`.
- Tablet app: build the designed screens, and the controls that go with them (it only shows the game so far).
- Tablet app: sound and lights. Needs the tablet's ALSA and udev libraries in `pad3-os/sysroot`, and the `sound` and `lights` features on.
- Tablet app: try it on the tablet: touch, staying awake, the TV page, and a Wi-Fi hotspot for when there is no router.
- `HelpMe.ttf`, which the overlay's timer uses, isn't in the repository, so it falls back to Impact.
