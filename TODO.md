# TODO

## Player model

- Stable player IDs, so names stop being identity in state and events.
- Seating order (join order today). Chef, Empath, Tea Lady, and No Dashii depend on neighbors.
- A "character changed" event. Swapping is the only option today, which gets Scarlet Woman, Imp self-kills, Pit-Hag, and Fang Gu wrong.
- Separate the real character from the one the player believes they are (Drunk, Lunatic).
- Decide whether swapping characters should offer to swap alignment too (right for a setup fix, wrong for the Barber).

## Day and votes

- Record the nominator (Virgin, Witch, Town Crier; one nomination per player per day).
- Separate being executed from dying (Devil's Advocate, Pacifist, Fool), and dying from looking dead (Zombuul).
- Exile for travelers: not an execution, and it doesn't spend dead votes.
- Record a day that ends without an execution (Mayor, Vortox).

## Reminders

- Give status effects a source and an expiry, so two "Drunk" effects don't merge and "Poisoned" can lapse on its own.

## Structure

- Validate commands inside `GameManager`, under the same lock as the dispatch.
- Store nomination outcomes in the event, so rule changes don't alter old games on replay.
- Traveler data for Sects & Violets and Bad Moon Rising.
