import type { CSSProperties } from "react";
import type { PlayerOut } from "@/api/types";
import { Hand, Ring, Strike } from "./Marks";
import { epitaph, fit, flatten } from "./town";

/** How wide the rows are, on the 1920 x 1080 wall. */
const WIDTH = 1840;

interface SeatsProps {
  players: PlayerOut[];
  /** Up for execution, or nominated. */
  marked?: string;
  markedAs?: string;
  /** Whose hands are up, while there is a vote. */
  voters?: string[];
  canVote?: string[];
}

/** Everyone where they sit: the circle on the storyteller's tablet, pressed
 * flat into two rows so that nobody is at the bottom of the wall. */
export function Seats({ players, ...marks }: SeatsProps) {
  const rows = flatten(players);
  const room = WIDTH / Math.max(rows[0].length, 1);
  return (
    <div className="seats">
      {rows.map((row, i) => (
        <div className="row" key={i}>
          {row.map((player) => (
            <Seat key={player.name} player={player} room={room} {...marks} />
          ))}
        </div>
      ))}
    </div>
  );
}

function Seat({
  player,
  room,
  marked,
  markedAs,
  voters,
  canVote,
}: Omit<SeatsProps, "players"> & { player: PlayerOut; room: number }) {
  const { name, is_alive: alive, character } = player;
  const isMarked = marked === name;
  const up = voters?.includes(name) ?? false;
  const out = voters !== undefined && canVote?.includes(name) === false;
  const classes = ["seat"];
  if (!alive) classes.push("dead");
  if (isMarked) classes.push("marked");
  if (up) classes.push("up");
  if (out && !up) classes.push("out");
  const traveler = character.category === "traveler" ? character.name : null;
  const sizes = {
    "--room": room,
    // In a full row short names stay near the size of the long ones.
    "--size": fit(name, Math.min(84, room * 0.24), room - 28),
    "--note": room < 260 ? 25 : 29,
  } as CSSProperties;
  return (
    <div className={classes.join(" ")} style={sizes}>
      {/* Always there, so that it can be lowered as well as raised. */}
      <div className="raised">
        <Hand className={up ? "hand up" : "hand"} />
      </div>
      <div className="name">
        {name}
        {!alive && <Strike />}
        {isMarked && !voters && <Ring />}
      </div>
      <div className="note">
        {isMarked ? markedAs : alive ? traveler : epitaph(player)}
        {/* A hand only ever means a vote being cast now. */}
        {!alive && player.has_used_dead_vote && <div>No vote left</div>}
      </div>
    </div>
  );
}
