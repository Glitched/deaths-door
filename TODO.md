# TODO

- Some Trouble Brewing ability text differs from the published tokens, most notably the Butler ("You cannot be drunk or poisoned") and the Baron ("You have no ability").
- iOS app: switch its night cards to the server's `night_steps[].cards`, and delete its own rules (`Models/NightActions`).
- iOS app: use `/game/vote/voter`, `Idempotency-Key`, and `/game/undo` + `/game/redo`.
